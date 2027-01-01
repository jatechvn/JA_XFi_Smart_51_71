use std::fs;
use std::io;
use std::path::Path;

use crate::{
    clamp_threshold_db_x10, clamp_unlatch_ms, ControlMode, DEFAULT_THRESHOLD_DB_X10,
    DEFAULT_UNLATCH_MS,
};

pub const CONFIG_DIR: &str = r"C:\ProgramData\JA_XFi_Smart_51_71";
pub const CONFIG_PATH: &str = r"C:\ProgramData\JA_XFi_Smart_51_71\config.ini";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersistedConfig {
    pub mode: ControlMode,
    pub unlatch_silence_ms: u32,
    pub threshold_db_x10: i32,
}

impl Default for PersistedConfig {
    fn default() -> Self {
        Self {
            mode: ControlMode::Auto,
            unlatch_silence_ms: DEFAULT_UNLATCH_MS,
            threshold_db_x10: DEFAULT_THRESHOLD_DB_X10,
        }
    }
}

impl PersistedConfig {
    pub fn load_default() -> Self {
        Self::load_from_path(Path::new(CONFIG_PATH)).unwrap_or_default()
    }

    pub fn load_from_path(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        Ok(Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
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
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        format!(
            "# JA_XFi_Smart_51_71 configuration\r\nmode={}\r\nunlatch_silence_ms={}\r\nthreshold_db_x10={}\r\n",
            self.mode.as_str(),
            clamp_unlatch_ms(self.unlatch_silence_ms),
            clamp_threshold_db_x10(self.threshold_db_x10),
        )
    }

    pub fn save_default(&self) -> io::Result<()> {
        self.save_to_path(Path::new(CONFIG_PATH))
    }

    pub fn save_to_path(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = self.serialize();
        let tmp_path = path.with_extension("ini.tmp");
        fs::write(&tmp_path, content.as_bytes())?;
        if fs::rename(&tmp_path, path).is_err() {
            let _ = fs::remove_file(path);
            if fs::rename(&tmp_path, path).is_err() {
                fs::write(path, content.as_bytes())?;
                let _ = fs::remove_file(&tmp_path);
            }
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
        };
        let s = cfg.serialize();
        assert_eq!(PersistedConfig::parse(&s), cfg);

        let clamped = PersistedConfig::parse("mode=invalid\nunlatch_silence_ms=10\nthreshold_db_x10=50\n");
        assert_eq!(clamped.mode, ControlMode::Auto);
        assert_eq!(clamped.unlatch_silence_ms, 200);
        assert_eq!(clamped.threshold_db_x10, -120);
    }

    #[test]
    fn config_save_and_reload_file() {
        let dir = std::env::temp_dir().join(format!("ja_xfi_cfg_test_{}", std::process::id()));
        let path = dir.join("config.ini");
        let cfg = PersistedConfig {
            mode: ControlMode::Bypass,
            unlatch_silence_ms: 1500,
            threshold_db_x10: -840,
        };
        cfg.save_to_path(&path).expect("save config");
        let loaded = PersistedConfig::load_from_path(&path).expect("load config");
        assert_eq!(loaded, cfg);
        let _ = fs::remove_dir_all(&dir);
    }
}
