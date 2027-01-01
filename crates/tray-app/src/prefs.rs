use core::mem::size_of;
use core::ptr;

use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, REG_DWORD, REG_SZ,
};

const PREFS_SUBKEY: &str = "Software\\JA_Tech\\JA_XFi_Smart_51_71";
const PERSONALIZE_SUBKEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePref {
    Auto,
    Dark,
    Light,
}

impl ThemePref {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::Auto,
        }
    }

    pub fn resolve_is_dark(self, windows_apps_light: bool) -> bool {
        match self {
            Self::Auto => !windows_apps_light,
            Self::Dark => true,
            Self::Light => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LangPref {
    Auto,
    En,
    Vi,
    Zh,
}

impl LangPref {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::Vi => "vi",
            Self::Zh => "zh",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Self::En,
            "vi" | "vn" | "vietnamese" => Self::Vi,
            "zh" | "cn" | "zh-cn" | "zh-tw" | "chinese" => Self::Zh,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiPrefs {
    pub theme: ThemePref,
    pub lang: LangPref,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            theme: ThemePref::Auto,
            lang: LangPref::Auto,
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn read_hkcu_string(subkey: &str, name: &str) -> Option<String> {
    let sk = to_wide_null(subkey);
    let vn = to_wide_null(name);
    let mut hkey: HKEY = ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut typ: u32 = 0;
        let mut buf = [0u16; 128];
        let mut cb: u32 = (buf.len() * 2) as u32;
        let st = RegQueryValueExW(
            hkey,
            vn.as_ptr(),
            ptr::null(),
            &mut typ,
            buf.as_mut_ptr() as *mut u8,
            &mut cb,
        );
        RegCloseKey(hkey);
        if st != 0 || typ != REG_SZ || cb < 2 {
            return None;
        }
        let units = (cb as usize / 2).min(buf.len());
        let len = buf[..units].iter().position(|&c| c == 0).unwrap_or(units);
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

fn read_hkcu_dword(subkey: &str, name: &str) -> Option<u32> {
    let sk = to_wide_null(subkey);
    let vn = to_wide_null(name);
    let mut hkey: HKEY = ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut typ: u32 = 0;
        let mut val: u32 = 0;
        let mut cb: u32 = size_of::<u32>() as u32;
        let st = RegQueryValueExW(
            hkey,
            vn.as_ptr(),
            ptr::null(),
            &mut typ,
            &mut val as *mut u32 as *mut u8,
            &mut cb,
        );
        RegCloseKey(hkey);
        if st == 0 && typ == REG_DWORD && cb == size_of::<u32>() as u32 {
            Some(val)
        } else {
            None
        }
    }
}

fn write_hkcu_string(subkey: &str, name: &str, value: &str) -> bool {
    let sk = to_wide_null(subkey);
    let vn = to_wide_null(name);
    let data = to_wide_null(value);
    let mut hkey: HKEY = ptr::null_mut();
    unsafe {
        if RegCreateKeyW(HKEY_CURRENT_USER, sk.as_ptr(), &mut hkey) != 0 {
            return false;
        }
        let ok = RegSetValueExW(
            hkey,
            vn.as_ptr(),
            0,
            REG_SZ,
            data.as_ptr() as *const u8,
            (data.len() * 2) as u32,
        ) == 0;
        RegCloseKey(hkey);
        ok
    }
}

impl UiPrefs {
    pub fn load() -> Self {
        let theme = read_hkcu_string(PREFS_SUBKEY, "Theme")
            .map(|s| ThemePref::from_str_loose(&s))
            .unwrap_or(ThemePref::Auto);
        let lang = read_hkcu_string(PREFS_SUBKEY, "Language")
            .map(|s| LangPref::from_str_loose(&s))
            .unwrap_or(LangPref::Auto);
        Self { theme, lang }
    }

    pub fn save(&self) -> bool {
        let a = write_hkcu_string(PREFS_SUBKEY, "Theme", self.theme.as_str());
        let b = write_hkcu_string(PREFS_SUBKEY, "Language", self.lang.as_str());
        a && b
    }
}

/// Returns `true` if Windows Apps theme is set to Light (`AppsUseLightTheme != 0`).
/// Defaults to `true` (Light) to match fresh Windows 11 defaults when the key is absent.
pub fn windows_apps_use_light_theme() -> bool {
    read_hkcu_dword(PERSONALIZE_SUBKEY, "AppsUseLightTheme")
        .map(|v| v != 0)
        .unwrap_or(true)
}

/// Returns `true` if Windows Taskbar/System theme is set to Light (`SystemUsesLightTheme != 0`).
/// Defaults to `true` (Light taskbar) to match fresh Windows 11 defaults when the key is absent.
pub fn windows_system_uses_light_theme() -> bool {
    read_hkcu_dword(PERSONALIZE_SUBKEY, "SystemUsesLightTheme")
        .map(|v| v != 0)
        .unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_theme_and_lang_prefs_pass() {
        assert_eq!(ThemePref::from_str_loose("auto"), ThemePref::Auto);
        assert_eq!(ThemePref::from_str_loose("DARK"), ThemePref::Dark);
        assert_eq!(ThemePref::from_str_loose(" light "), ThemePref::Light);
        assert_eq!(ThemePref::from_str_loose("unknown"), ThemePref::Auto);

        assert!(ThemePref::Auto.resolve_is_dark(false));
        assert!(!ThemePref::Auto.resolve_is_dark(true));
        assert!(ThemePref::Dark.resolve_is_dark(true));
        assert!(!ThemePref::Light.resolve_is_dark(false));

        assert_eq!(LangPref::from_str_loose("en"), LangPref::En);
        assert_eq!(LangPref::from_str_loose("VI"), LangPref::Vi);
        assert_eq!(LangPref::from_str_loose("zh-CN"), LangPref::Zh);
        assert_eq!(LangPref::from_str_loose("cn"), LangPref::Zh);
        assert_eq!(LangPref::from_str_loose("fr"), LangPref::Auto);
    }
}
