use core::mem::size_of;
use core::ptr;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NOSOUND, NIIF_WARNING,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenuEx, HICON, ICONINFO, MFT_RADIOCHECK,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RIGHTBUTTON, WM_NULL,
};
use xfi_shared_ipc::{ActiveState, ControlMode};

use crate::autostart;
use crate::i18n::Strings;
use crate::prefs::{LangPref, ThemePref};

pub const WM_TRAYICON: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;
pub const TRAY_ICON_ID: u32 = 1;

pub const IDM_MODE_AUTO: usize = 1001;
pub const IDM_MODE_FORCE_71: usize = 1002;
pub const IDM_MODE_FORCE_51: usize = 1003;
pub const IDM_MODE_BYPASS: usize = 1004;

pub const IDM_UPMIX: usize = 1005;

pub const IDM_UNLATCH_1500: usize = 1101;
pub const IDM_UNLATCH_2500: usize = 1102;
pub const IDM_UNLATCH_5000: usize = 1103;

pub const IDM_THRESH_60: usize = 1201;
pub const IDM_THRESH_72: usize = 1202;
pub const IDM_THRESH_84: usize = 1203;

pub const IDM_THEME_AUTO: usize = 1401;
pub const IDM_THEME_DARK: usize = 1402;
pub const IDM_THEME_LIGHT: usize = 1403;

pub const IDM_LANG_AUTO: usize = 1501;
pub const IDM_LANG_EN: usize = 1502;
pub const IDM_LANG_VI: usize = 1503;
pub const IDM_LANG_ZH: usize = 1504;

pub const IDM_SHOW_POPUP: usize = 1301;
pub const IDM_AUTOSTART: usize = 1302;
pub const IDM_EXIT: usize = 1303;
pub const IDM_ABOUT: usize = 1304;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Idle,
    Stereo20,
    Stereo20Upmix,
    Auto51,
    Auto51Native,
    Auto71,
    Force71,
    Force51,
    Bypass,
}

impl IconKind {
    pub fn from_state(live: bool, state: ActiveState, mode: ControlMode) -> Self {
        if mode == ControlMode::Bypass {
            return Self::Bypass;
        }
        if !live {
            return Self::Idle;
        }
        match state {
            ActiveState::Idle => Self::Idle,
            ActiveState::Stereo20 => Self::Stereo20,
            ActiveState::Stereo20Upmix => Self::Stereo20Upmix,
            ActiveState::Auto51Redirect => Self::Auto51,
            ActiveState::Auto51Native => Self::Auto51Native,
            ActiveState::Auto71Latched => Self::Auto71,
            ActiveState::Force71 => Self::Force71,
            ActiveState::Force51ToSide => Self::Force51,
            ActiveState::Bypass => Self::Bypass,
        }
    }

    fn colors(self) -> IconStyle {
        match self {
            Self::Idle => ((100, 116, 139), (248, 250, 252), &GLYPH_A),
            Self::Stereo20 => ((0, 102, 255), (255, 255, 255), &GLYPH_2),
            Self::Stereo20Upmix => ((6, 182, 212), (255, 255, 255), &GLYPH_2),
            Self::Auto51 => ((16, 185, 129), (255, 255, 255), &GLYPH_5),
            Self::Auto51Native => ((6, 182, 212), (255, 255, 255), &GLYPH_5),
            Self::Auto71 => ((6, 182, 212), (255, 255, 255), &GLYPH_7),
            Self::Force71 => ((124, 58, 237), (255, 255, 255), &GLYPH_7),
            Self::Force51 => ((245, 158, 11), (15, 23, 42), &GLYPH_5),
            Self::Bypass => ((225, 29, 72), (255, 255, 255), &GLYPH_B),
        }
    }
}

type IconStyle = ((u8, u8, u8), (u8, u8, u8), &'static [u8; 7]);

const GLYPH_2: [u8; 7] = [
    0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
];
const GLYPH_5: [u8; 7] = [
    0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
];
const GLYPH_7: [u8; 7] = [
    0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
];
const GLYPH_A: [u8; 7] = [
    0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
];
const GLYPH_B: [u8; 7] = [
    0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
];

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Copies as much of `text` as fits, always leaving a terminating NUL.
fn copy_truncated<const N: usize>(dst: &mut [u16; N], text: &str) {
    dst.fill(0);
    for (slot, unit) in dst[..N - 1].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

/// Renders a crisp anti-aliased 32x32 ARGB badge icon purely in memory (no .ico asset needed).
fn create_badge_icon(kind: IconKind, taskbar_is_light: bool) -> HICON {
    const SIZE: i32 = 32;
    let ((br, bg, bb), (fr, fg, fb), glyph) = kind.colors();

    unsafe {
        let mut bi: BITMAPINFO = core::mem::zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = SIZE;
        bi.bmiHeader.biHeight = -SIZE;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let mut bits_ptr: *mut core::ffi::c_void = ptr::null_mut();
        let hdc = CreateCompatibleDC(ptr::null_mut());
        if hdc.is_null() {
            return ptr::null_mut();
        }
        let hbm_color =
            CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits_ptr, ptr::null_mut(), 0);
        if hbm_color.is_null() || bits_ptr.is_null() {
            if !hbm_color.is_null() {
                DeleteObject(hbm_color);
            }
            DeleteDC(hdc);
            return ptr::null_mut();
        }

        let pixels = core::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize);
        let center = 15.5_f32;
        let radius = 14.2_f32;

        for y in 0..SIZE {
            for x in 0..SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let dist = (dx * dx + dy * dy).sqrt();

                let alpha = (radius + 0.6 - dist).clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    pixels[(y * SIZE + x) as usize] = 0;
                    continue;
                }

                // Contrast ring tuned for light vs dark Windows taskbar
                let rim_factor = if dist > radius - 1.5 {
                    if taskbar_is_light {
                        0.72
                    } else {
                        1.15
                    }
                } else {
                    1.0
                };
                let grad = 1.07 - (y as f32 / SIZE as f32) * 0.16;
                let mut r = (br as f32 * grad * rim_factor).clamp(0.0, 255.0);
                let mut g = (bg as f32 * grad * rim_factor).clamp(0.0, 255.0);
                let mut b = (bb as f32 * grad * rim_factor).clamp(0.0, 255.0);

                let gx = (x - 11) / 2;
                let gy = (y - 9) / 2;
                if (11..21).contains(&x)
                    && (9..23).contains(&y)
                    && (glyph[gy as usize] & (1 << (4 - gx))) != 0
                {
                    r = fr as f32;
                    g = fg as f32;
                    b = fb as f32;
                }

                let a_u8 = (alpha * 255.0).round() as u32;
                let r_u8 = (r * alpha).round() as u32;
                let g_u8 = (g * alpha).round() as u32;
                let b_u8 = (b * alpha).round() as u32;
                pixels[(y * SIZE + x) as usize] = (a_u8 << 24) | (r_u8 << 16) | (g_u8 << 8) | b_u8;
            }
        }

        let mask_bytes = [0u8; (SIZE * SIZE / 8) as usize];
        let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, mask_bytes.as_ptr() as *const _);
        if hbm_mask.is_null() {
            DeleteObject(hbm_color);
            DeleteDC(hdc);
            return ptr::null_mut();
        }

        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&icon_info);

        DeleteObject(hbm_mask);
        DeleteObject(hbm_color);
        DeleteDC(hdc);
        hicon
    }
}

pub struct TrayIcon {
    hwnd: HWND,
    current_icon: HICON,
    current_key: Option<(IconKind, bool)>,
    current_tip: String,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            current_icon: ptr::null_mut(),
            current_key: None,
            current_tip: String::new(),
            added: false,
        }
    }

    pub fn add_or_restore(&mut self, kind: IconKind, taskbar_is_light: bool, tip: &str) {
        self.added = false;
        self.update(kind, taskbar_is_light, tip);
    }

    pub fn update(&mut self, kind: IconKind, taskbar_is_light: bool, tip: &str) {
        let key = (kind, taskbar_is_light);
        let icon_changed = self.current_key != Some(key) || self.current_icon.is_null();
        let tip_changed = self.current_tip != tip;
        if self.added && !icon_changed && !tip_changed {
            return;
        }

        let mut old_icon: HICON = ptr::null_mut();
        if icon_changed {
            old_icon = self.current_icon;
            self.current_icon = create_badge_icon(kind, taskbar_is_light);
            self.current_key = Some(key);
        }
        if tip_changed {
            self.current_tip = tip.to_string();
        }

        let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = self.current_icon;
        copy_truncated(&mut nid.szTip, &self.current_tip);

        unsafe {
            let msg = if self.added { NIM_MODIFY } else { NIM_ADD };
            let mut ok = Shell_NotifyIconW(msg, &nid) != 0;
            if !ok && msg == NIM_MODIFY {
                // Taskbar may have silently dropped the icon; retry with NIM_ADD
                ok = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            }
            if ok {
                self.added = true;
            }
            if !old_icon.is_null() {
                DestroyIcon(old_icon);
            }
        }
    }
}

impl TrayIcon {
    /// Shows a Windows notification. It is silent because Do Not Disturb can hide
    /// it; the caller beeps so that the user notices either way.
    pub fn show_warning(&self, title: &str, body: &str) {
        let mut nid: NOTIFYICONDATAW = unsafe { core::mem::zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_WARNING | NIIF_NOSOUND;
        copy_truncated(&mut nid.szInfoTitle, title);
        copy_truncated(&mut nid.szInfo, body);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let mut nid: NOTIFYICONDATAW = core::mem::zeroed();
                nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = self.hwnd;
                nid.uID = TRAY_ICON_ID;
                Shell_NotifyIconW(NIM_DELETE, &nid);
                self.added = false;
            }
            if !self.current_icon.is_null() {
                DestroyIcon(self.current_icon);
                self.current_icon = ptr::null_mut();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_context_menu(
    hwnd: HWND,
    strs: &Strings,
    mode: ControlMode,
    stereo_upmix: bool,
    unlatch_ms: u32,
    threshold_db_x10: i32,
    theme_pref: ThemePref,
    lang_pref: LangPref,
) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }

        let add_radio = |m, id, text: &str, checked: bool| {
            let flags =
                MF_STRING | MFT_RADIOCHECK | if checked { MF_CHECKED } else { MF_UNCHECKED };
            let w = to_wide_null(text);
            AppendMenuW(m, flags, id, w.as_ptr());
        };

        add_radio(
            menu,
            IDM_MODE_AUTO,
            strs.mode_menu(ControlMode::Auto),
            mode == ControlMode::Auto,
        );
        add_radio(
            menu,
            IDM_MODE_FORCE_71,
            strs.mode_menu(ControlMode::Force71Native),
            mode == ControlMode::Force71Native,
        );
        add_radio(
            menu,
            IDM_MODE_FORCE_51,
            strs.mode_menu(ControlMode::Force51ToSide),
            mode == ControlMode::Force51ToSide,
        );
        add_radio(
            menu,
            IDM_MODE_BYPASS,
            strs.mode_menu(ControlMode::Bypass),
            mode == ControlMode::Bypass,
        );

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        let upmix_flags = MF_STRING
            | if stereo_upmix {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let upmix_txt = to_wide_null(strs.menu_upmix);
        AppendMenuW(menu, upmix_flags, IDM_UPMIX, upmix_txt.as_ptr());

        let sub_unlatch = CreatePopupMenu();
        if !sub_unlatch.is_null() {
            add_radio(sub_unlatch, IDM_UNLATCH_1500, "1.5s", unlatch_ms == 1500);
            let lbl_25 = format!("2.5s{}", strs.menu_default_suffix);
            add_radio(sub_unlatch, IDM_UNLATCH_2500, &lbl_25, unlatch_ms == 2500);
            add_radio(sub_unlatch, IDM_UNLATCH_5000, "5.0s", unlatch_ms == 5000);
            let title = to_wide_null(strs.menu_unlatch);
            if AppendMenuW(menu, MF_POPUP, sub_unlatch as usize, title.as_ptr()) == 0 {
                DestroyMenu(sub_unlatch);
            }
        }

        let sub_thresh = CreatePopupMenu();
        if !sub_thresh.is_null() {
            add_radio(
                sub_thresh,
                IDM_THRESH_60,
                strs.menu_thresh_60,
                threshold_db_x10 == -600,
            );
            add_radio(
                sub_thresh,
                IDM_THRESH_72,
                strs.menu_thresh_72,
                threshold_db_x10 == -720,
            );
            add_radio(
                sub_thresh,
                IDM_THRESH_84,
                strs.menu_thresh_84,
                threshold_db_x10 == -840,
            );
            let title = to_wide_null(strs.menu_thresh);
            if AppendMenuW(menu, MF_POPUP, sub_thresh as usize, title.as_ptr()) == 0 {
                DestroyMenu(sub_thresh);
            }
        }

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        let sub_theme = CreatePopupMenu();
        if !sub_theme.is_null() {
            add_radio(
                sub_theme,
                IDM_THEME_AUTO,
                strs.menu_theme_auto,
                theme_pref == ThemePref::Auto,
            );
            add_radio(
                sub_theme,
                IDM_THEME_DARK,
                strs.menu_theme_dark,
                theme_pref == ThemePref::Dark,
            );
            add_radio(
                sub_theme,
                IDM_THEME_LIGHT,
                strs.menu_theme_light,
                theme_pref == ThemePref::Light,
            );
            let title = to_wide_null(strs.menu_theme);
            if AppendMenuW(menu, MF_POPUP, sub_theme as usize, title.as_ptr()) == 0 {
                DestroyMenu(sub_theme);
            }
        }

        let sub_lang = CreatePopupMenu();
        if !sub_lang.is_null() {
            add_radio(
                sub_lang,
                IDM_LANG_AUTO,
                strs.menu_lang_auto,
                lang_pref == LangPref::Auto,
            );
            add_radio(sub_lang, IDM_LANG_EN, "English", lang_pref == LangPref::En);
            add_radio(
                sub_lang,
                IDM_LANG_VI,
                "Tiếng Việt",
                lang_pref == LangPref::Vi,
            );
            add_radio(sub_lang, IDM_LANG_ZH, "简体中文", lang_pref == LangPref::Zh);
            let title = to_wide_null(strs.menu_lang);
            if AppendMenuW(menu, MF_POPUP, sub_lang as usize, title.as_ptr()) == 0 {
                DestroyMenu(sub_lang);
            }
        }

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        let show_txt = to_wide_null(strs.menu_show_popup);
        AppendMenuW(menu, MF_STRING, IDM_SHOW_POPUP, show_txt.as_ptr());

        let about_txt = to_wide_null(&format!(
            "{} ({})",
            strs.menu_about,
            crate::popup::APP_VERSION
        ));
        AppendMenuW(menu, MF_STRING, IDM_ABOUT, about_txt.as_ptr());

        let auto_flags = MF_STRING
            | if autostart::is_enabled() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let auto_txt = to_wide_null(strs.menu_autostart);
        AppendMenuW(menu, auto_flags, IDM_AUTOSTART, auto_txt.as_ptr());

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        let exit_txt = to_wide_null(strs.menu_exit);
        AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_txt.as_ptr());

        let mut pt: POINT = core::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenuEx(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passed_through_51_source_shows_a_cyan_5() {
        let style = |state| IconKind::from_state(true, state, ControlMode::Auto).colors();
        let (native_51, native_71, redirect) = (
            style(ActiveState::Auto51Native),
            style(ActiveState::Auto71Latched),
            style(ActiveState::Auto51Redirect),
        );
        assert_eq!((native_51.0, native_51.2), (native_71.0, &GLYPH_5));
        assert_eq!(native_71.2, &GLYPH_7);
        assert_eq!(redirect.2, &GLYPH_5);
        assert_ne!(native_51.0, redirect.0);
        let upmix = style(ActiveState::Stereo20Upmix);
        assert_eq!((upmix.0, upmix.2), (native_71.0, &GLYPH_2));
    }
}
