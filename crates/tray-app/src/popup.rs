use core::mem::size_of;
use core::ptr;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject,
    GetTextExtentPoint32W, SelectObject, CLEARTYPE_QUALITY, DEFAULT_CHARSET, FF_DONTCARE,
    FW_BOLD, FW_MEDIUM, FW_NORMAL, HDC, HFONT, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, SetWindowPos, SystemParametersInfoW, HWND_TOPMOST, SPI_GETWORKAREA, SWP_SHOWWINDOW,
};
use xfi_shared_ipc::{ActiveState, ControlMode, TelemetrySnapshot, NUM_CHANNELS};

use crate::meter::{draw_channel_meters, draw_meter_strip, draw_text_line, fill_round_rect, rgb};

pub const BASE_W: i32 = 408;
pub const BASE_H: i32 = 440;
const DWMWCP_ROUND: i32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    None,
    CloseBtn,
    Mode(ControlMode),
    Unlatch(u32),
}

pub struct PopupLayout {
    pub close_btn: RECT,
    pub mode_btns: [(ControlMode, RECT); 4],
    pub unlatch_btns: [(u32, RECT); 3],
}

impl PopupLayout {
    pub fn compute(w: i32, h: i32, scale: f32) -> Self {
        let s = |v: i32| ((v as f32) * scale).round() as i32;
        let pad = s(14);
        let inner_w = w - pad * 2;

        let close_btn = RECT {
            left: w - pad - s(26),
            top: s(12),
            right: w - pad,
            bottom: s(38),
        };

        let mode_y = s(64);
        let mode_h = s(29);
        let gap = s(6);
        let btn_w = (inner_w - gap * 3) / 4;
        let modes = [
            ControlMode::Auto,
            ControlMode::Force71Native,
            ControlMode::Force51ToSide,
            ControlMode::Bypass,
        ];
        let mut mode_btns = [(ControlMode::Auto, unsafe { core::mem::zeroed() }); 4];
        for (i, m) in modes.iter().enumerate() {
            let lx = pad + (i as i32) * (btn_w + gap);
            let rx = if i == 3 { pad + inner_w } else { lx + btn_w };
            mode_btns[i] = (
                *m,
                RECT {
                    left: lx,
                    top: mode_y,
                    right: rx,
                    bottom: mode_y + mode_h,
                },
            );
        }

        let unlatch_y = h - s(38);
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

        Self {
            close_btn,
            mode_btns,
            unlatch_btns,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> HitTarget {
        if pt_in(self.close_btn, x, y) {
            return HitTarget::CloseBtn;
        }
        for (m, r) in self.mode_btns {
            if pt_in(r, x, y) {
                return HitTarget::Mode(m);
            }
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

pub fn apply_win11_style(hwnd: HWND) {
    unsafe {
        let dark: i32 = 1;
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
    let mut work: RECT = unsafe { core::mem::zeroed() };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0);
        let x = (work.right - w - margin).max(work.left);
        let y = (work.bottom - h - margin).max(work.top);
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
    }
}

fn make_font(height: i32, weight: i32) -> HFONT {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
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

unsafe fn draw_centered_text(hdc: HDC, r: RECT, text: &str, color: u32, font: HFONT) {
    let old_f = SelectObject(hdc, font);
    let w: Vec<u16> = text.encode_utf16().collect();
    let mut sz: windows_sys::Win32::Foundation::SIZE = core::mem::zeroed();
    GetTextExtentPoint32W(hdc, w.as_ptr(), w.len() as i32, &mut sz);
    let x = r.left + ((r.right - r.left) - sz.cx) / 2;
    let y = r.top + ((r.bottom - r.top) - sz.cy) / 2;
    SelectObject(hdc, old_f);
    draw_text_line(hdc, x, y, text, color, font);
}

pub struct UiFonts {
    scale: f32,
    title: HFONT,
    body: HFONT,
    label: HFONT,
    small: HFONT,
}

impl UiFonts {
    pub fn new(scale: f32) -> Self {
        let s = |v: i32| ((v as f32) * scale).round().max(8.0) as i32;
        Self {
            scale,
            title: make_font(s(14), FW_BOLD as i32),
            body: make_font(s(12), FW_MEDIUM as i32),
            label: make_font(s(11), FW_BOLD as i32),
            small: make_font(s(10), FW_NORMAL as i32),
        }
    }

    pub fn ensure_scale(&mut self, scale: f32) {
        if (self.scale - scale).abs() > 0.05 {
            self.destroy();
            *self = Self::new(scale);
        }
    }

    fn destroy(&mut self) {
        unsafe {
            if !self.title.is_null() { DeleteObject(self.title); self.title = ptr::null_mut(); }
            if !self.body.is_null() { DeleteObject(self.body); self.body = ptr::null_mut(); }
            if !self.label.is_null() { DeleteObject(self.label); self.label = ptr::null_mut(); }
            if !self.small.is_null() { DeleteObject(self.small); self.small = ptr::null_mut(); }
        }
    }
}

impl Drop for UiFonts {
    fn drop(&mut self) {
        self.destroy();
    }
}

fn state_badge_color(live: bool, state: ActiveState, mode: ControlMode) -> (u32, &'static str) {
    if mode == ControlMode::Bypass {
        return (rgb(185, 56, 56), "Bypass");
    }
    if !live {
        return (rgb(71, 80, 95), "Standby");
    }
    match state {
        ActiveState::Idle => (rgb(71, 80, 95), "Idle"),
        ActiveState::Stereo20 => (rgb(37, 99, 235), "2.0 Stereo"),
        ActiveState::Auto51Redirect => (rgb(16, 150, 108), "Auto 5.1→Side"),
        ActiveState::Auto71Latched => (rgb(8, 145, 178), "Auto 7.1 Latch"),
        ActiveState::Force71 => (rgb(124, 58, 237), "Force 7.1"),
        ActiveState::Force51ToSide => (rgb(217, 119, 6), "Force 5.1→Side"),
        ActiveState::Bypass => (rgb(185, 56, 56), "Bypass"),
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_popup(
    hwnd: HWND,
    hdc: HDC,
    scale: f32,
    fonts: &mut UiFonts,
    snap: &TelemetrySnapshot,
    live: bool,
    connected: bool,
    display_in_peak: &[f32; NUM_CHANNELS],
    display_out_peak: &[f32; NUM_CHANNELS],
    display_in_rms: &[f32; NUM_CHANNELS],
    display_out_rms: &[f32; NUM_CHANNELS],
    hover: HitTarget,
) {
    fonts.ensure_scale(scale);
    let s = |v: i32| ((v as f32) * scale).round() as i32;

    let mut cr: RECT = core::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let w = cr.right - cr.left;
    let h = cr.bottom - cr.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let mem_dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, bmp);

    let layout = PopupLayout::compute(w, h, scale);
    let pad = s(14);
    let inner_w = w - pad * 2;

    // Background canvas + subtle border
    fill_round_rect(
        mem_dc,
        RECT { left: 0, top: 0, right: w, bottom: h },
        0,
        rgb(19, 22, 28),
        Some(rgb(48, 54, 66)),
    );

    // Header
    draw_text_line(mem_dc, pad, s(12), "X-Fi Smart 5.1 / 7.1", rgb(241, 245, 249), fonts.title);

    let (badge_bg, badge_label) = state_badge_color(live, snap.active_state, snap.mode);
    let badge_w = s(106);
    let badge_rect = RECT {
        left: layout.close_btn.left - badge_w - s(8),
        top: s(14),
        right: layout.close_btn.left - s(8),
        bottom: s(36),
    };
    fill_round_rect(mem_dc, badge_rect, s(10), badge_bg, None);
    draw_centered_text(mem_dc, badge_rect, badge_label, rgb(255, 255, 255), fonts.small);

    let sr_khz = (snap.sample_rate_hz as f32) / 1000.0;
    let host_txt = if !connected {
        "Chờ audiodg.exe khởi tạo...".to_string()
    } else if live {
        format!("{:.1} kHz • audiodg Live (PID {})", sr_khz, snap.host_pid)
    } else {
        format!("{:.1} kHz • audiodg Standby", sr_khz)
    };
    draw_text_line(
        mem_dc,
        pad,
        s(35),
        &host_txt,
        if live { rgb(148, 163, 184) } else { rgb(120, 128, 144) },
        fonts.small,
    );

    // Close button
    let close_bg = if hover == HitTarget::CloseBtn { rgb(58, 65, 78) } else { rgb(32, 36, 44) };
    fill_round_rect(mem_dc, layout.close_btn, s(6), close_bg, None);
    draw_centered_text(mem_dc, layout.close_btn, "×", rgb(226, 232, 240), fonts.title);

    // 4 Mode buttons
    for (m, r) in layout.mode_btns {
        let active = snap.mode == m;
        let hovered = hover == HitTarget::Mode(m);
        let fill = if active {
            match m {
                ControlMode::Auto => rgb(16, 148, 108),
                ControlMode::Force71Native => rgb(124, 58, 237),
                ControlMode::Force51ToSide => rgb(217, 119, 6),
                ControlMode::Bypass => rgb(185, 56, 56),
            }
        } else if hovered {
            rgb(44, 50, 62)
        } else {
            rgb(30, 34, 42)
        };
        let border = if active { None } else { Some(rgb(52, 58, 72)) };
        fill_round_rect(mem_dc, r, s(7), fill, border);
        draw_centered_text(
            mem_dc,
            r,
            m.short_label(),
            if active { rgb(255, 255, 255) } else { rgb(203, 213, 225) },
            fonts.label,
        );
    }

    // 8-Channel IN/OUT meters
    draw_channel_meters(
        mem_dc,
        pad,
        s(108),
        inner_w,
        scale,
        display_in_peak,
        display_out_peak,
        display_in_rms,
        display_out_rms,
        snap.redirect_mix,
        fonts.label,
        fonts.small,
    );

    // Footer: redirect mix bar + unlatch countdown
    let mix_top = h - s(76);
    let mix_pct = (snap.redirect_mix * 100.0).round() as i32;
    let latch_txt = if snap.mode == ControlMode::Auto && snap.latched_71 && live {
        format!(
            "Redirect Mix: {}%  •  Nhả chốt sau {:.1}s",
            mix_pct,
            (snap.unlatch_remaining_ms as f32) / 1000.0
        )
    } else if snap.redirect_mix >= 0.99 {
        "Redirect Mix: 100% (5.1 RL/RR → SL/SR)".to_string()
    } else if snap.redirect_mix <= 0.01 {
        "Redirect Mix: 0% (7.1 Native / Bypass)".to_string()
    } else {
        format!("Redirect Mix: {}% (Đang chuyển mượt)", mix_pct)
    };
    draw_text_line(mem_dc, pad, mix_top, &latch_txt, rgb(176, 186, 202), fonts.small);

    draw_meter_strip(
        mem_dc,
        pad,
        mix_top + s(18),
        inner_w,
        s(6),
        snap.redirect_mix,
        0.0,
        rgb(16, 185, 129),
        rgb(209, 250, 229),
        rgb(32, 36, 44),
    );

    // Unlatch quick buttons row
    draw_text_line(
        mem_dc,
        pad,
        h - s(34),
        "Nhả chốt 7.1 (im lặng):",
        rgb(148, 163, 184),
        fonts.small,
    );
    for (ms, r) in layout.unlatch_btns {
        let active = snap.unlatch_silence_ms == ms;
        let hovered = hover == HitTarget::Unlatch(ms);
        let fill = if active {
            rgb(51, 65, 85)
        } else if hovered {
            rgb(40, 46, 58)
        } else {
            rgb(27, 31, 38)
        };
        let border = if active { Some(rgb(56, 189, 248)) } else { Some(rgb(48, 54, 66)) };
        fill_round_rect(mem_dc, r, s(5), fill, border);
        let lbl = format!("{:.1}s", (ms as f32) / 1000.0);
        draw_centered_text(
            mem_dc,
            r,
            &lbl,
            if active { rgb(186, 230, 253) } else { rgb(176, 186, 202) },
            fonts.small,
        );
    }

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
}
