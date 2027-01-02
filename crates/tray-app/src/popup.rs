use core::mem::size_of;
use core::ptr;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, Ellipse, GetMonitorInfoW, GetTextExtentPoint32W, LineTo,
    MonitorFromPoint, MoveToEx, SelectObject, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, FF_DONTCARE, FW_BOLD, FW_MEDIUM, FW_NORMAL, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PS_SOLID, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, SetWindowPos, SystemParametersInfoW, HWND_TOPMOST,
    SPI_GETWORKAREA, SWP_SHOWWINDOW,
};
use xfi_shared_ipc::{ActiveState, ControlMode, TelemetrySnapshot, UpmixStatus, NUM_CHANNELS};

use crate::i18n::{strings, Lang, Strings};
use crate::meter::{
    draw_channel_meters, draw_meter_strip, draw_text_centered, draw_text_line, fill_circle,
    fill_round_rect,
};
use crate::theme::{rgb, UiPalette};

pub const BASE_W: i32 = 436;
pub const BASE_H: i32 = 468;
pub const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
pub const WEBSITE_URL: &str = "https://jatechvn.com";
const DWMWCP_ROUND: i32 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitTarget {
    None,
    InfoBtn,
    ThemeBtn,
    CloseBtn,
    Mode(ControlMode),
    Unlatch(u32),
    Upmix,
    WebsiteLink,
    AboutBackBtn,
}

pub struct PopupLayout {
    pub info_btn: RECT,
    pub theme_btn: RECT,
    pub close_btn: RECT,
    pub dock_rect: RECT,
    pub mode_btns: [(ControlMode, RECT); 4],
    pub card_rect: RECT,
    pub website_btn: RECT,
    pub about_back_btn: RECT,
    pub unlatch_btns: [(u32, RECT); 3],
    pub upmix_btn: RECT,
}

impl PopupLayout {
    pub fn compute(w: i32, h: i32, scale: f32) -> Self {
        let s = |v: i32| ((v as f32) * scale).round() as i32;
        let pad = s(12);
        let inner_w = w - pad * 2;

        let close_btn = RECT {
            left: w - pad - s(24),
            top: s(13),
            right: w - pad,
            bottom: s(37),
        };
        let theme_btn = RECT {
            left: close_btn.left - s(28),
            top: s(13),
            right: close_btn.left - s(4),
            bottom: s(37),
        };
        let info_btn = RECT {
            left: theme_btn.left - s(28),
            top: s(13),
            right: theme_btn.left - s(4),
            bottom: s(37),
        };

        let dock_rect = RECT {
            left: pad,
            top: s(64),
            right: pad + inner_w,
            bottom: s(99),
        };
        let dock_pad = s(3);
        let gap = s(4);
        let btn_w = (inner_w - dock_pad * 2 - gap * 3) / 4;
        let modes = [
            ControlMode::Auto,
            ControlMode::Force71Native,
            ControlMode::Force51ToSide,
            ControlMode::Bypass,
        ];
        let mut mode_btns = [(ControlMode::Auto, unsafe { core::mem::zeroed() }); 4];
        for (i, m) in modes.iter().enumerate() {
            let lx = dock_rect.left + dock_pad + (i as i32) * (btn_w + gap);
            let rx = if i == 3 {
                dock_rect.right - dock_pad
            } else {
                lx + btn_w
            };
            mode_btns[i] = (
                *m,
                RECT {
                    left: lx,
                    top: dock_rect.top + dock_pad,
                    right: rx,
                    bottom: dock_rect.bottom - dock_pad,
                },
            );
        }

        let card_rect = RECT {
            left: pad,
            top: s(109),
            right: pad + inner_w,
            bottom: h - s(88),
        };

        let website_btn = RECT {
            left: card_rect.left + s(14),
            top: card_rect.top + s(152),
            right: card_rect.right - s(14),
            bottom: card_rect.top + s(190),
        };

        let about_back_btn = RECT {
            left: card_rect.right - s(14) - s(166),
            top: card_rect.bottom - s(14) - s(28),
            right: card_rect.right - s(14),
            bottom: card_rect.bottom - s(14),
        };

        let unlatch_y = h - s(36);
        let unlatch_h = s(24);
        let ub_w = s(44);
        let ub_gap = s(5);
        let mut unlatch_btns = [(1500u32, unsafe { core::mem::zeroed() }); 3];
        let vals = [1500u32, 2500u32, 5000u32];
        let total_ub_w = ub_w * 3 + ub_gap * 2;
        let start_x = w - pad - total_ub_w;
        for (i, v) in vals.iter().enumerate() {
            let lx = start_x + (i as i32) * (ub_w + ub_gap);
            unlatch_btns[i] = (
                *v,
                RECT {
                    left: lx,
                    top: unlatch_y,
                    right: lx + ub_w,
                    bottom: unlatch_y + unlatch_h,
                },
            );
        }

        let footer_top = h - s(78);
        let upmix_btn = RECT {
            left: w - pad - s(72),
            top: footer_top + s(4),
            right: w - pad,
            bottom: footer_top + s(24),
        };

        Self {
            info_btn,
            theme_btn,
            close_btn,
            dock_rect,
            mode_btns,
            card_rect,
            website_btn,
            about_back_btn,
            unlatch_btns,
            upmix_btn,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32, about_open: bool) -> HitTarget {
        if pt_in(self.close_btn, x, y) {
            return HitTarget::CloseBtn;
        }
        if pt_in(self.theme_btn, x, y) {
            return HitTarget::ThemeBtn;
        }
        if pt_in(self.info_btn, x, y) {
            return HitTarget::InfoBtn;
        }
        for (m, r) in self.mode_btns {
            if pt_in(r, x, y) {
                return HitTarget::Mode(m);
            }
        }
        if about_open {
            if pt_in(self.website_btn, x, y) {
                return HitTarget::WebsiteLink;
            }
            if pt_in(self.about_back_btn, x, y) {
                return HitTarget::AboutBackBtn;
            }
        }
        if pt_in(self.upmix_btn, x, y) {
            return HitTarget::Upmix;
        }
        for (ms, r) in self.unlatch_btns {
            if pt_in(r, x, y) {
                return HitTarget::Unlatch(ms);
            }
        }
        HitTarget::None
    }
}

#[inline]
fn pt_in(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub fn apply_win11_style(hwnd: HWND, is_dark: bool) {
    unsafe {
        let dark: i32 = i32::from(is_dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
        let corner: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
    }
}

pub fn position_bottom_right(hwnd: HWND, scale: f32) {
    let w = ((BASE_W as f32) * scale).round() as i32;
    let h = ((BASE_H as f32) * scale).round() as i32;
    let margin = (12.0 * scale).round() as i32;
    unsafe {
        let mut pt: POINT = core::mem::zeroed();
        let _ = GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = core::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let work = if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0 {
            mi.rcWork
        } else {
            let mut wr: RECT = core::mem::zeroed();
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wr as *mut RECT as *mut _, 0);
            wr
        };
        let x = (work.right - w - margin).max(work.left);
        let y = (work.bottom - h - margin).max(work.top);
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
    }
}

fn make_font(face_name: &str, height: i32, weight: i32) -> HFONT {
    let mut face: Vec<u16> = face_name.encode_utf16().collect();
    face.push(0);
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            FF_DONTCARE as u32,
            face.as_ptr(),
        )
    }
}

pub struct UiFonts {
    scale: f32,
    is_zh: bool,
    title: HFONT,
    body: HFONT,
    label: HFONT,
    small: HFONT,
    mono: HFONT,
    mono_bold: HFONT,
}

impl UiFonts {
    pub fn new(scale: f32, lang: Lang) -> Self {
        let s = |v: i32| ((v as f32) * scale).round().max(8.0) as i32;
        let face = lang.ui_font_face();
        Self {
            scale,
            is_zh: lang == Lang::Zh,
            title: make_font(face, s(13), FW_BOLD as i32),
            body: make_font(face, s(12), FW_MEDIUM as i32),
            label: make_font(face, s(11), FW_BOLD as i32),
            small: make_font(face, s(10), FW_NORMAL as i32),
            mono: make_font("Consolas", s(10), FW_NORMAL as i32),
            mono_bold: make_font("Consolas", s(10), FW_BOLD as i32),
        }
    }

    pub fn ensure(&mut self, scale: f32, lang: Lang) {
        let want_zh = lang == Lang::Zh;
        if (self.scale - scale).abs() > 0.05 || self.is_zh != want_zh {
            self.destroy();
            *self = Self::new(scale, lang);
        }
    }

    fn destroy(&mut self) {
        unsafe {
            for f in [
                &mut self.title,
                &mut self.body,
                &mut self.label,
                &mut self.small,
                &mut self.mono,
                &mut self.mono_bold,
            ] {
                if !(*f).is_null() {
                    DeleteObject(*f);
                    *f = ptr::null_mut();
                }
            }
        }
    }
}

impl Drop for UiFonts {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Vector-drawn Sun (when currently dark, click -> light) or Moon (when currently light, click -> dark).
unsafe fn draw_theme_icon(hdc: HDC, r: RECT, is_dark: bool, color: u32, bg: u32, scale: f32) {
    let cx = (r.left + r.right) / 2;
    let cy = (r.top + r.bottom) / 2;
    let s = |v: i32| ((v as f32) * scale).round().max(1.0) as i32;

    if is_dark {
        // Sun icon
        let core_r = s(3);
        fill_circle(hdc, cx, cy, core_r, color);
        let pen = CreatePen(PS_SOLID, s(1), color);
        let old_p = SelectObject(hdc, pen);
        let r1 = s(5);
        let r2 = s(7);
        let diag1 = s(4);
        let diag2 = s(5);
        let rays = [
            (0, -r1, 0, -r2),
            (0, r1, 0, r2),
            (-r1, 0, -r2, 0),
            (r1, 0, r2, 0),
            (-diag1, -diag1, -diag2, -diag2),
            (diag1, -diag1, diag2, -diag2),
            (-diag1, diag1, -diag2, diag2),
            (diag1, diag1, diag2, diag2),
        ];
        for (x1, y1, x2, y2) in rays {
            MoveToEx(hdc, cx + x1, cy + y1, ptr::null_mut());
            LineTo(hdc, cx + x2, cy + y2);
        }
        SelectObject(hdc, old_p);
        DeleteObject(pen);
    } else {
        // Crescent Moon icon
        let outer_r = s(6);
        let brush = CreateSolidBrush(color);
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_b = SelectObject(hdc, brush);
        let old_p = SelectObject(hdc, pen);
        Ellipse(hdc, cx - outer_r, cy - outer_r, cx + outer_r, cy + outer_r);
        SelectObject(hdc, old_p);
        SelectObject(hdc, old_b);
        DeleteObject(pen);
        DeleteObject(brush);

        let cut_r = s(5);
        fill_circle(hdc, cx + s(3), cy - s(2), cut_r, bg);
    }
}

fn host_status(strs: &Strings, connected: bool, live: bool, snap: &TelemetrySnapshot) -> String {
    if !connected {
        return strs.host_waiting.to_string();
    }
    let sr_khz = (snap.sample_rate_hz as f32) / 1000.0;
    if !live {
        return format!("{:.1} kHz • {}", sr_khz, strs.host_standby);
    }
    let status = format!("{:.1} kHz • {} ({})", sr_khz, strs.host_live, snap.host_pid);
    // The meters show one instance only, so say when others are running.
    if snap.active_instances > 1 {
        format!("{status} ×{}", snap.active_instances)
    } else {
        status
    }
}

/// Vector-drawn crisp `i` info icon matching the Sun/Moon header icon style.
unsafe fn draw_info_icon(hdc: HDC, r: RECT, color: u32, scale: f32) {
    let cx = (r.left + r.right) / 2;
    let cy = (r.top + r.bottom) / 2;
    let s = |v: i32| ((v as f32) * scale).round().max(1.0) as i32;

    fill_circle(hdc, cx, cy - s(4), s(1), color);
    let pen = CreatePen(PS_SOLID, s(2), color);
    let old_p = SelectObject(hdc, pen);
    MoveToEx(hdc, cx, cy - s(1), ptr::null_mut());
    LineTo(hdc, cx, cy + s(5));
    SelectObject(hdc, old_p);
    DeleteObject(pen);
}

unsafe fn text_width(hdc: HDC, text: &str, font: HFONT) -> i32 {
    let old_f = SelectObject(hdc, font);
    let w: Vec<u16> = text.encode_utf16().collect();
    let mut sz: windows_sys::Win32::Foundation::SIZE = core::mem::zeroed();
    GetTextExtentPoint32W(hdc, w.as_ptr(), w.len() as i32, &mut sz);
    SelectObject(hdc, old_f);
    sz.cx
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_about_card(
    hdc: HDC,
    layout: &PopupLayout,
    scale: f32,
    palette: &UiPalette,
    strs: &Strings,
    fonts: &UiFonts,
    hover: HitTarget,
) {
    let s = |v: i32| ((v as f32) * scale).round() as i32;
    let c = layout.card_rect;
    let pad = s(14);
    let x = c.left + pad;

    // Brand header row
    let badge = RECT {
        left: x,
        top: c.top + s(16),
        right: x + s(34),
        bottom: c.top + s(50),
    };
    fill_round_rect(hdc, badge, s(9), palette.primary, None);
    draw_text_centered(hdc, badge, "JA", rgb(255, 255, 255), fonts.body);

    let tx = badge.right + s(12);
    draw_text_line(
        hdc,
        tx,
        c.top + s(15),
        "JA X-Fi Smart 5.1 / 7.1",
        palette.text_primary,
        fonts.title,
    );
    let meta = format!("{APP_VERSION}  •  SHM v2  •  Windows 10/11 x64");
    draw_text_line(
        hdc,
        tx,
        c.top + s(36),
        &meta,
        palette.text_muted,
        fonts.mono,
    );

    // Subtle divider
    let div_y = c.top + s(64);
    let pen = CreatePen(PS_SOLID, 1, palette.border_default);
    let old_p = SelectObject(hdc, pen);
    MoveToEx(hdc, x, div_y, ptr::null_mut());
    LineTo(hdc, c.right - pad, div_y);
    SelectObject(hdc, old_p);
    DeleteObject(pen);

    // Description & author
    draw_text_line(
        hdc,
        x,
        c.top + s(78),
        strs.about_summary_1,
        palette.text_secondary,
        fonts.small,
    );
    draw_text_line(
        hdc,
        x,
        c.top + s(96),
        strs.about_summary_2,
        palette.text_secondary,
        fonts.small,
    );
    draw_text_line(
        hdc,
        x,
        c.top + s(126),
        strs.about_author_label,
        palette.text_muted,
        fonts.small,
    );

    // Clickable website card (https://jatechvn.com)
    let wb = layout.website_btn;
    let wb_hovered = hover == HitTarget::WebsiteLink;
    let wb_fill = if wb_hovered {
        palette.pill_bg(palette.card_hover_bg, palette.primary)
    } else {
        palette.pill_bg(palette.card_bg, palette.primary)
    };
    let wb_border = palette.pill_border(palette.card_bg, palette.primary);
    fill_round_rect(hdc, wb, s(8), wb_fill, Some(wb_border));
    let link_color = if palette.is_dark {
        palette.cyan
    } else {
        palette.primary
    };
    draw_text_line(
        hdc,
        wb.left + s(12),
        wb.top + s(11),
        WEBSITE_URL,
        link_color,
        fonts.mono_bold,
    );
    let hint = format!("{} ↗", strs.about_website_hint);
    let hint_w = text_width(hdc, &hint, fonts.small);
    draw_text_line(
        hdc,
        wb.right - s(12) - hint_w,
        wb.top + s(12),
        &hint,
        palette.text_secondary,
        fonts.small,
    );

    // Back button
    let bb = layout.about_back_btn;
    let bb_hovered = hover == HitTarget::AboutBackBtn;
    let bb_fill = if bb_hovered {
        palette.card_hover_bg
    } else {
        palette.sub_card_bg
    };
    fill_round_rect(hdc, bb, s(7), bb_fill, Some(palette.border_default));
    draw_text_centered(
        hdc,
        bb,
        strs.about_back_btn,
        palette.text_primary,
        fonts.label,
    );
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_popup(
    hwnd: HWND,
    hdc: HDC,
    scale: f32,
    palette: &UiPalette,
    lang: Lang,
    fonts: &mut UiFonts,
    snap: &TelemetrySnapshot,
    live: bool,
    connected: bool,
    display_in_peak: &[f32; NUM_CHANNELS],
    display_out_peak: &[f32; NUM_CHANNELS],
    display_in_rms: &[f32; NUM_CHANNELS],
    display_out_rms: &[f32; NUM_CHANNELS],
    hover: HitTarget,
    about_open: bool,
) {
    fonts.ensure(scale, lang);
    let strs = strings(lang);
    let s = |v: i32| ((v as f32) * scale).round() as i32;

    let mut cr: RECT = core::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let w = cr.right - cr.left;
    let h = cr.bottom - cr.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let mem_dc = CreateCompatibleDC(hdc);
    if mem_dc.is_null() {
        return;
    }
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    if bmp.is_null() {
        DeleteDC(mem_dc);
        return;
    }
    let old_bmp = SelectObject(mem_dc, bmp);

    let layout = PopupLayout::compute(w, h, scale);
    let pad = s(12);
    let inner_w = w - pad * 2;

    // 1. Canvas background + subtle outer border
    fill_round_rect(
        mem_dc,
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        0,
        palette.bg_canvas,
        Some(palette.border_default),
    );

    // 2. Header band (opaque Bento strip)
    let header_h = s(54);
    fill_round_rect(
        mem_dc,
        RECT {
            left: 1,
            top: 1,
            right: w - 1,
            bottom: header_h,
        },
        0,
        palette.header_bg,
        None,
    );
    let sep_pen = CreatePen(PS_SOLID, 1, palette.border_default);
    let old_p = SelectObject(mem_dc, sep_pen);
    MoveToEx(mem_dc, 1, header_h, ptr::null_mut());
    LineTo(mem_dc, w - 1, header_h);
    SelectObject(mem_dc, old_p);
    DeleteObject(sep_pen);

    // Brand badge "JA"
    let brand_rect = RECT {
        left: pad,
        top: s(13),
        right: pad + s(26),
        bottom: s(39),
    };
    fill_round_rect(mem_dc, brand_rect, s(7), palette.primary, None);
    draw_text_centered(mem_dc, brand_rect, "JA", rgb(255, 255, 255), fonts.label);

    let title_x = brand_rect.right + s(8);
    let title_text = "X-Fi Smart 5.1/7.1";
    draw_text_line(
        mem_dc,
        title_x,
        s(10),
        title_text,
        palette.text_primary,
        fonts.title,
    );
    let title_w = text_width(mem_dc, title_text, fonts.title);
    draw_text_line(
        mem_dc,
        title_x + title_w + s(6),
        s(13),
        APP_VERSION,
        palette.text_muted,
        fonts.mono,
    );

    let host_txt = host_status(strs, connected, live, snap);
    draw_text_line(
        mem_dc,
        title_x,
        s(31),
        &host_txt,
        if live {
            palette.text_secondary
        } else {
            palette.text_muted
        },
        fonts.mono,
    );

    // Status pill with colored indicator dot
    let accent = palette.state_accent(live, snap.active_state, snap.mode);
    let badge_label = strs.state_badge(live, snap.active_state, snap.mode);
    let badge_w = s(98);
    let badge_rect = RECT {
        left: layout.info_btn.left - badge_w - s(6),
        top: s(14),
        right: layout.info_btn.left - s(6),
        bottom: s(36),
    };
    let pill_bg = palette.pill_bg(palette.header_bg, accent);
    let pill_border = palette.pill_border(palette.header_bg, accent);
    fill_round_rect(mem_dc, badge_rect, s(11), pill_bg, Some(pill_border));
    fill_circle(
        mem_dc,
        badge_rect.left + s(10),
        (badge_rect.top + badge_rect.bottom) / 2,
        s(3),
        accent,
    );
    let text_rect = RECT {
        left: badge_rect.left + s(16),
        top: badge_rect.top,
        right: badge_rect.right - s(4),
        bottom: badge_rect.bottom,
    };
    draw_text_centered(mem_dc, text_rect, badge_label, accent, fonts.small);

    // Info / About button (`i`)
    let info_bg = if about_open {
        palette.pill_bg(palette.header_bg, palette.primary)
    } else if hover == HitTarget::InfoBtn {
        palette.card_hover_bg
    } else {
        palette.sub_card_bg
    };
    let info_border = if about_open {
        palette.pill_border(palette.header_bg, palette.primary)
    } else {
        palette.border_default
    };
    let info_fg = if about_open {
        if palette.is_dark {
            palette.cyan
        } else {
            palette.primary
        }
    } else {
        palette.text_secondary
    };
    fill_round_rect(mem_dc, layout.info_btn, s(6), info_bg, Some(info_border));
    draw_info_icon(mem_dc, layout.info_btn, info_fg, scale);

    // Theme toggle button (Sun / Moon vector icon)
    let theme_bg = if hover == HitTarget::ThemeBtn {
        palette.card_hover_bg
    } else {
        palette.sub_card_bg
    };
    fill_round_rect(
        mem_dc,
        layout.theme_btn,
        s(6),
        theme_bg,
        Some(palette.border_default),
    );
    draw_theme_icon(
        mem_dc,
        layout.theme_btn,
        palette.is_dark,
        palette.text_secondary,
        theme_bg,
        scale,
    );

    // Close button
    let close_bg = if hover == HitTarget::CloseBtn {
        palette.pill_bg(palette.header_bg, palette.rose)
    } else {
        palette.sub_card_bg
    };
    let close_fg = if hover == HitTarget::CloseBtn {
        palette.rose
    } else {
        palette.text_secondary
    };
    fill_round_rect(
        mem_dc,
        layout.close_btn,
        s(6),
        close_bg,
        Some(palette.border_default),
    );
    draw_text_centered(mem_dc, layout.close_btn, "×", close_fg, fonts.title);

    // 3. Mode segmented dock
    fill_round_rect(
        mem_dc,
        layout.dock_rect,
        s(9),
        palette.sub_card_bg,
        Some(palette.border_default),
    );
    for (m, r) in layout.mode_btns {
        let active = snap.mode == m;
        let hovered = hover == HitTarget::Mode(m);
        let m_accent = palette.mode_accent(m);
        let fill = if active {
            m_accent
        } else if hovered {
            palette.card_hover_bg
        } else {
            palette.sub_card_bg
        };
        let fg = if active {
            palette.active_button_text(m_accent)
        } else {
            palette.text_secondary
        };
        fill_round_rect(mem_dc, r, s(7), fill, None);
        draw_text_centered(mem_dc, r, strs.mode_short(m), fg, fonts.label);
    }

    // 4. 8-channel Bento meter card OR inline About card
    fill_round_rect(
        mem_dc,
        layout.card_rect,
        s(10),
        palette.card_bg,
        Some(palette.border_default),
    );
    if about_open {
        paint_about_card(mem_dc, &layout, scale, palette, strs, fonts, hover);
    } else {
        draw_channel_meters(
            mem_dc,
            layout.card_rect.left + s(9),
            layout.card_rect.top + s(8),
            (layout.card_rect.right - layout.card_rect.left) - s(18),
            scale,
            palette,
            strs,
            display_in_peak,
            display_out_peak,
            display_in_rms,
            display_out_rms,
            snap.redirect_mix,
            fonts.small,
            fonts.mono,
            fonts.mono_bold,
        );
    }

    // 5. Footer Bento strip
    let footer_top = h - s(78);
    fill_round_rect(
        mem_dc,
        RECT {
            left: 1,
            top: footer_top,
            right: w - 1,
            bottom: h - 1,
        },
        0,
        palette.header_bg,
        None,
    );
    let fsep_pen = CreatePen(PS_SOLID, 1, palette.border_default);
    let old_fp = SelectObject(mem_dc, fsep_pen);
    MoveToEx(mem_dc, 1, footer_top, ptr::null_mut());
    LineTo(mem_dc, w - 1, footer_top);
    SelectObject(mem_dc, old_fp);
    DeleteObject(fsep_pen);

    let mix_top = footer_top + s(9);
    let mix_pct = (snap.redirect_mix * 100.0).round() as i32;
    let latch_txt = if live && snap.active_state == ActiveState::Stereo20Upmix {
        strs.upmix_active.to_string()
    } else if live && snap.stereo_upmix && snap.upmix_status == UpmixStatus::Unavailable {
        // The code tells a missing card from a refused format when someone asks for help.
        format!("{} (0x{:08X})", strs.upmix_missing, snap.upmix_error)
    } else if snap.mode == ControlMode::Auto
        && snap.latched_71
        && live
        && snap.unlatch_remaining_ms > 0
    {
        format!(
            "{}: {}%  •  {} {:.1}s",
            strs.mix_prefix,
            mix_pct,
            strs.mix_unlatch_in,
            (snap.unlatch_remaining_ms as f32) / 1000.0
        )
    } else if snap.redirect_mix >= 0.99 {
        strs.mix_redirect_full.to_string()
    } else if snap.redirect_mix <= 0.01 {
        strs.mix_native_zero.to_string()
    } else {
        format!("{}: {}% ({})", strs.mix_prefix, mix_pct, strs.mix_fading)
    };
    draw_text_line(
        mem_dc,
        pad,
        mix_top,
        &latch_txt,
        palette.text_secondary,
        fonts.small,
    );

    draw_meter_strip(
        mem_dc,
        pad,
        mix_top + s(18),
        inner_w,
        s(6),
        snap.redirect_mix,
        0.0,
        palette.emerald,
        palette.emerald,
        palette.rose,
        palette.meter_track,
    );

    draw_text_line(
        mem_dc,
        pad,
        h - s(31),
        strs.unlatch_label,
        palette.text_muted,
        fonts.small,
    );
    let toggles = [(
        layout.upmix_btn,
        HitTarget::Upmix,
        snap.stereo_upmix,
        strs.upmix_btn.to_string(),
        fonts.small,
    )]
    .into_iter()
    .chain(layout.unlatch_btns.into_iter().map(|(ms, r)| {
        (
            r,
            HitTarget::Unlatch(ms),
            snap.unlatch_silence_ms == ms,
            format!("{:.1}s", (ms as f32) / 1000.0),
            fonts.mono_bold,
        )
    }));
    for (r, target, active, lbl, font) in toggles {
        let hovered = hover == target;
        let fill = if active {
            palette.pill_bg(palette.header_bg, palette.cyan)
        } else if hovered {
            palette.card_hover_bg
        } else {
            palette.sub_card_bg
        };
        let border = if active {
            Some(palette.pill_border(palette.header_bg, palette.cyan))
        } else {
            Some(palette.border_default)
        };
        let fg = if active {
            palette.cyan
        } else {
            palette.text_secondary
        };
        fill_round_rect(mem_dc, r, s(5), fill, border);
        draw_text_centered(mem_dc, r, &lbl, fg, font);
    }

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_names_the_instance_count_only_when_it_matters() {
        let strs = strings(Lang::En);
        let snap = |active_instances| TelemetrySnapshot {
            host_pid: 1234,
            active_instances,
            ..TelemetrySnapshot::default()
        };
        assert_eq!(
            host_status(strs, true, true, &snap(1)),
            "48.0 kHz • Live (1234)"
        );
        assert_eq!(
            host_status(strs, true, true, &snap(2)),
            "48.0 kHz • Live (1234) ×2"
        );
        assert_eq!(
            host_status(strs, true, false, &snap(2)),
            "48.0 kHz • Standby"
        );
        assert_eq!(host_status(strs, false, false, &snap(0)), strs.host_waiting);
    }

    #[test]
    fn header_buttons_do_not_overlap_and_about_hits_are_gated() {
        let layout = PopupLayout::compute(BASE_W, BASE_H, 1.0);
        assert!(layout.info_btn.left > 0);
        assert!(layout.info_btn.right <= layout.theme_btn.left);
        assert!(layout.theme_btn.right <= layout.close_btn.left);
        assert!(layout.close_btn.right <= BASE_W);

        let info_cx = (layout.info_btn.left + layout.info_btn.right) / 2;
        let info_cy = (layout.info_btn.top + layout.info_btn.bottom) / 2;
        assert_eq!(layout.hit_test(info_cx, info_cy, false), HitTarget::InfoBtn);
        assert_eq!(layout.hit_test(info_cx, info_cy, true), HitTarget::InfoBtn);

        let upmix = layout.upmix_btn;
        let (ux, uy) = (
            (upmix.left + upmix.right) / 2,
            (upmix.top + upmix.bottom) / 2,
        );
        assert_eq!(layout.hit_test(ux, uy, false), HitTarget::Upmix);
        assert!(upmix.top > layout.card_rect.bottom);
        assert!(upmix.bottom < layout.unlatch_btns[0].1.top);

        let wb_cx = (layout.website_btn.left + layout.website_btn.right) / 2;
        let wb_cy = (layout.website_btn.top + layout.website_btn.bottom) / 2;
        assert_eq!(layout.hit_test(wb_cx, wb_cy, false), HitTarget::None);
        assert_eq!(layout.hit_test(wb_cx, wb_cy, true), HitTarget::WebsiteLink);

        let bb_cx = (layout.about_back_btn.left + layout.about_back_btn.right) / 2;
        let bb_cy = (layout.about_back_btn.top + layout.about_back_btn.bottom) / 2;
        assert_eq!(layout.hit_test(bb_cx, bb_cy, false), HitTarget::None);
        assert_eq!(layout.hit_test(bb_cx, bb_cy, true), HitTarget::AboutBackBtn);
    }
}
