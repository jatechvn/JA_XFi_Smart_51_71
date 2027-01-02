use core::sync::atomic::{AtomicU64, Ordering};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
use std::path::Path;

use crate::{
    clamp_threshold_db_x10, clamp_unlatch_ms, ControlMode, DEFAULT_THRESHOLD_DB_X10,
    DEFAULT_UNLATCH_MS,
};

pub const CONFIG_DIR: &str = r"C:\ProgramData\JA_XFi_Smart_51_71";
pub const CONFIG_PATH: &str = r"C:\ProgramData\JA_XFi_Smart_51_71\config.ini";

const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[link(name = "kernel32")]
extern "system" {
    fn MoveFileExW(
        lp_existing_file_name: *const u16,
        lp_new_file_name: *const u16,
        dw_flags: u32,
    ) -> i32;
}

fn path_to_wide_null(p: &Path) -> Vec<u16> {
    let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
    v.push(0);
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersistedConfig {
    pub mode: ControlMode,
    pub unlatch_silence_ms: u32,
    pub threshold_db_x10: i32,
    /// Spread 2.0 sources over all speakers with CMSS-3D.
    pub stereo_upmix: bool,
}

impl Default for PersistedConfig {
    fn default() -> Self {
        Self {
            mode: ControlMode::Auto,
            unlatch_silence_ms: DEFAULT_UNLATCH_MS,
            threshold_db_x10: DEFAULT_THRESHOLD_DB_X10,
            stereo_upmix: false,
        }
    }
}

/// Notepad can save the INI as UTF-16 or with a UTF-8 BOM, and comments may hold
/// ANSI bytes. Keys and values are ASCII, so a lossy decode keeps them intact.
fn decode_ini(bytes: &[u8]) -> io::Result<String> {
    let utf16 = |to_unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| to_unit([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xFF, 0xFE, ..] => utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => utf16(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    // UTF-16 without a BOM, or a damaged file: no key would match, and the
    // result would look like a file that holds only defaults.
    if text.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "config.ini is not a text file in a supported encoding",
        ));
    }
    Ok(text)
}

impl PersistedConfig {
    /// For the audio plugin and the first paint, which must start regardless.
    /// Anything that writes the file back needs `load_for_edit` instead.
    pub fn load_default() -> Self {
        Self::load_from_path(Path::new(CONFIG_PATH)).unwrap_or_default()
    }

    /// Only a missing file means defaults. Any other failure is returned, so
    /// changing one field cannot replace unread settings with defaults.
    pub fn load_for_edit(path: &Path) -> io::Result<Self> {
        match Self::load_from_path(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            result => result,
        }
    }

    pub fn load_from_path(path: &Path) -> io::Result<Self> {
        Ok(Self::parse(&decode_ini(&fs::read(path)?)?))
    }

    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with(';')
                || line.starts_with('[')
            {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim();
                match key.as_str() {
                    "mode" => {
                        if let Some(m) = ControlMode::from_str_loose(val) {
                            cfg.mode = m;
                        }
                    }
                    "unlatch_silence_ms" => {
                        if let Ok(ms) = val.parse::<u32>() {
                            cfg.unlatch_silence_ms = clamp_unlatch_ms(ms);
                        }
                    }
                    "threshold_db_x10" => {
                        if let Ok(db) = val.parse::<i32>() {
                            cfg.threshold_db_x10 = clamp_threshold_db_x10(db);
                        }
                    }
                    "stereo_upmix" => match val.to_ascii_lowercase().as_str() {
                        "1" | "true" | "on" => cfg.stereo_upmix = true,
                        "0" | "false" | "off" => cfg.stereo_upmix = false,
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        format!(
            "# JA_XFi_Smart_51_71 configuration\r\nmode={}\r\nunlatch_silence_ms={}\r\nthreshold_db_x10={}\r\nstereo_upmix={}\r\n",
            self.mode.as_str(),
            clamp_unlatch_ms(self.unlatch_silence_ms),
            clamp_threshold_db_x10(self.threshold_db_x10),
            u8::from(self.stereo_upmix),
        )
    }

    /// Serializes settings edits across Tray processes, including separate
    /// sessions. Under the lock, `next` computes the new values, the file is
    /// written, and only then `apply` changes the live control. A failed save
    /// therefore never leaves audio in a state that a restart would undo.
    pub fn update_file(
        path: &Path,
        next: impl FnOnce() -> io::Result<Self>,
        apply: impl FnOnce(),
    ) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let lock_path = path.with_extension("ini.lock");
        let mut retries = 0;
        let _guard = loop {
            match OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(&lock_path)
            {
                Ok(file) => break file,
                Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) && retries < 10 => {
                    retries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        };
        let config = next()?;
        config.save_to_path(path)?;
        apply();
        Ok(config)
    }

    /// Saves atomically using a unique temp file in the same directory and `MoveFileExW`
    /// with `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`.
    /// Never removes the existing valid target file before replacement succeeds.
    pub fn save_to_path(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;

        let content = self.serialize();
        let pid = std::process::id();
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let stem = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.ini");
        let tmp_path = parent.join(format!("{stem}.{pid}.{seq}.tmp"));

        let write_res = (|| -> io::Result<()> {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)?;
            f.write_all(content.as_bytes())?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(e);
        }

        let src_w = path_to_wide_null(&tmp_path);
        let dst_w = path_to_wide_null(path);
        let ok = unsafe {
            MoveFileExW(
                src_w.as_ptr(),
                dst_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = io::Error::last_os_error();
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_and_clamping() {
        let cfg = PersistedConfig {
            mode: ControlMode::Force71Native,
            unlatch_silence_ms: 5000,
            threshold_db_x10: -600,
            stereo_upmix: true,
        };
        let s = cfg.serialize();
        assert_eq!(PersistedConfig::parse(&s), cfg);

        let clamped =
            PersistedConfig::parse("mode=invalid\nunlatch_silence_ms=10\nthreshold_db_x10=50\n");
        assert_eq!(clamped.mode, ControlMode::Auto);
        assert_eq!(clamped.unlatch_silence_ms, 200);
        assert_eq!(clamped.threshold_db_x10, -120);
        // Files of older versions have no such line.
        assert!(!clamped.stereo_upmix);
        assert!(!PersistedConfig::parse("stereo_upmix=1\nstereo_upmix=off\n").stereo_upmix);
    }

    #[test]
    fn config_save_and_reload_file() {
        let dir = std::env::temp_dir().join(format!("ja_xfi_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.ini");
        let cfg = PersistedConfig {
            mode: ControlMode::Bypass,
            unlatch_silence_ms: 1500,
            threshold_db_x10: -840,
            stereo_upmix: true,
        };
        cfg.save_to_path(&path).expect("save config");
        let loaded = PersistedConfig::load_from_path(&path).expect("load config");
        assert_eq!(loaded, cfg);

        // Saving to a read-only target must fail AND preserve the previous valid file!
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms).unwrap();

        let overwrite = PersistedConfig {
            mode: ControlMode::Force51ToSide,
            unlatch_silence_ms: 5000,
            threshold_db_x10: -600,
            stereo_upmix: true,
        };
        assert!(overwrite.save_to_path(&path).is_err());
        let still_old = PersistedConfig::load_from_path(&path).expect("old file intact");
        assert_eq!(still_old, cfg);

        // Restore writable bit so temp dir cleans up cleanly
        let mut perms = fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = fs::set_permissions(&path, perms);
        let _ = fs::remove_dir_all(&dir);
    }

    const CUSTOM: PersistedConfig = PersistedConfig {
        mode: ControlMode::Bypass,
        unlatch_silence_ms: 7000,
        threshold_db_x10: -720,
        stereo_upmix: true,
    };

    fn temp_ini(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ja_xfi_cfg_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("config.ini")
    }

    #[test]
    fn encodings_written_by_notepad_keep_every_field() {
        let path = temp_ini("encoding");
        let text = "mode=bypass\r\nunlatch_silence_ms=7000\r\nstereo_upmix=1\r\n";
        let utf16 = |bom: bool, unit: fn(u16) -> [u8; 2]| -> Vec<u8> {
            let bom = if bom { "\u{feff}" } else { "" };
            format!("{bom}{text}")
                .encode_utf16()
                .flat_map(unit)
                .collect()
        };
        let readable = [
            text.as_bytes().to_vec(),
            [b"\xef\xbb\xbf", text.as_bytes()].concat(),
            [b"# \xe9\r\n", text.as_bytes()].concat(),
            utf16(true, u16::to_le_bytes),
            utf16(true, u16::to_be_bytes),
        ];
        for bytes in readable {
            fs::write(&path, &bytes).unwrap();
            assert_eq!(
                PersistedConfig::load_for_edit(&path).unwrap(),
                CUSTOM,
                "{bytes:x?}"
            );
        }

        fs::write(&path, utf16(false, u16::to_le_bytes)).unwrap();
        assert!(PersistedConfig::load_for_edit(&path).is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn only_a_missing_file_counts_as_defaults_for_edits() {
        let path = temp_ini("unreadable");
        let edit = || {
            PersistedConfig::update_file(
                &path,
                || {
                    PersistedConfig::load_for_edit(&path).map(|cfg| PersistedConfig {
                        threshold_db_x10: -600,
                        ..cfg
                    })
                },
                || {},
            )
        };
        assert_eq!(edit().unwrap().unlatch_silence_ms, DEFAULT_UNLATCH_MS);

        CUSTOM.save_to_path(&path).unwrap();
        // Delete sharing lets the replace succeed, so only the failed read can
        // stop the edit from storing defaults over the unread settings.
        const FILE_SHARE_DELETE: u32 = 4;
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_DELETE)
            .open(&path)
            .unwrap();
        assert!(edit().is_err());
        drop(holder);
        assert_eq!(PersistedConfig::load_from_path(&path).unwrap(), CUSTOM);
        assert_eq!(
            edit().unwrap(),
            PersistedConfig {
                threshold_db_x10: -600,
                ..CUSTOM
            }
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn live_control_changes_only_after_the_file_was_saved() {
        let path = temp_ini("order");
        CUSTOM.save_to_path(&path).unwrap();
        let wanted = PersistedConfig {
            mode: ControlMode::Force71Native,
            ..CUSTOM
        };
        let applied = core::cell::Cell::new(false);
        let run = || PersistedConfig::update_file(&path, || Ok(wanted), || applied.set(true));

        const FILE_SHARE_READ: u32 = 1;
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        assert!(run().is_err());
        assert!(!applied.get(), "live changed although the file did not");
        drop(holder);

        assert_eq!(run().unwrap(), wanted);
        assert!(applied.get());
        assert_eq!(PersistedConfig::load_from_path(&path).unwrap(), wanted);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
