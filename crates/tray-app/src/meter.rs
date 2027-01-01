use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreatePen, CreateSolidBrush, DeleteObject, Ellipse, GetTextExtentPoint32W, LineTo, MoveToEx,
    RoundRect, SelectObject, SetBkMode, SetTextColor, TextOutW, HDC, HFONT, PS_SOLID, TRANSPARENT,
};
use xfi_shared_ipc::{linear_to_db, CHANNEL_NAMES, NUM_CHANNELS};

use crate::i18n::Strings;
use crate::theme::UiPalette;

pub const MIN_DB: f32 = -72.0;
pub const MAX_DB: f32 = 0.0;

pub fn norm_db(linear: f32) -> f32 {
    if linear <= 1.0e-6 || !linear.is_finite() {
        0.0
    } else {
        ((linear_to_db(linear) - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0)
    }
}

pub fn format_db(linear: f32) -> String {
    if linear <= 2.5e-4 || !linear.is_finite() {
        "-∞".to_string()
    } else {
        let db = linear_to_db(linear);
        if db <= -72.0 {
            "-∞".to_string()
        } else {
            format!("{:.0} dB", db)
        }
    }
}

pub unsafe fn fill_round_rect(hdc: HDC, r: RECT, radius: i32, fill: u32, border: Option<u32>) {
    let brush = CreateSolidBrush(fill);
    let pen = match border {
        Some(c) => CreatePen(PS_SOLID, 1, c),
        None => CreatePen(PS_SOLID, 1, fill),
    };
    let old_b = SelectObject(hdc, brush);
    let old_p = SelectObject(hdc, pen);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    DeleteObject(pen);
    DeleteObject(brush);
}

pub unsafe fn fill_circle(hdc: HDC, cx: i32, cy: i32, r: i32, fill: u32) {
    let brush = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, 1, fill);
    let old_b = SelectObject(hdc, brush);
    let old_p = SelectObject(hdc, pen);
    Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    DeleteObject(pen);
    DeleteObject(brush);
}

pub unsafe fn draw_text_line(hdc: HDC, x: i32, y: i32, text: &str, color: u32, font: HFONT) {
    let old_f = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let w: Vec<u16> = text.encode_utf16().collect();
    TextOutW(hdc, x, y, w.as_ptr(), w.len() as i32);
    SelectObject(hdc, old_f);
}

pub unsafe fn draw_text_right(hdc: HDC, right_x: i32, y: i32, text: &str, color: u32, font: HFONT) {
    let old_f = SelectObject(hdc, font);
    let w: Vec<u16> = text.encode_utf16().collect();
    let mut sz: SIZE = core::mem::zeroed();
    GetTextExtentPoint32W(hdc, w.as_ptr(), w.len() as i32, &mut sz);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    TextOutW(hdc, right_x - sz.cx, y, w.as_ptr(), w.len() as i32);
    SelectObject(hdc, old_f);
}

pub unsafe fn draw_text_centered(hdc: HDC, r: RECT, text: &str, color: u32, font: HFONT) {
    let old_f = SelectObject(hdc, font);
    let w: Vec<u16> = text.encode_utf16().collect();
    let mut sz: SIZE = core::mem::zeroed();
    GetTextExtentPoint32W(hdc, w.as_ptr(), w.len() as i32, &mut sz);
    let x = r.left + ((r.right - r.left) - sz.cx) / 2;
    let y = r.top + ((r.bottom - r.top) - sz.cy) / 2;
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    TextOutW(hdc, x, y, w.as_ptr(), w.len() as i32);
    SelectObject(hdc, old_f);
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_meter_strip(
    hdc: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    rms_norm: f32,
    peak_norm: f32,
    fill_color: u32,
    peak_color: u32,
    clip_color: u32,
    bg_color: u32,
) {
    let track = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    fill_round_rect(hdc, track, (h / 2).max(2), bg_color, None);

    let fill_w = ((w as f32) * rms_norm.clamp(0.0, 1.0)).round() as i32;
    if fill_w >= 2 {
        let bar = RECT {
            left: x,
            top: y,
            right: (x + fill_w).min(x + w),
            bottom: y + h,
        };
        let bar_c = if rms_norm > 0.96 {
            clip_color
        } else {
            fill_color
        };
        fill_round_rect(hdc, bar, (h / 2).max(2), bar_c, None);
    }

    if peak_norm > 0.015 {
        let px = x + ((w as f32) * peak_norm.clamp(0.0, 1.0)).round() as i32;
        let px_clamped = px.clamp(x + 1, x + w - 1);
        let tick_c = if peak_norm > 0.97 {
            clip_color
        } else {
            peak_color
        };
        let pen = CreatePen(PS_SOLID, 2, tick_c);
        let old_p = SelectObject(hdc, pen);
        MoveToEx(hdc, px_clamped, y, core::ptr::null_mut());
        LineTo(hdc, px_clamped, y + h);
        SelectObject(hdc, old_p);
        DeleteObject(pen);
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_channel_meters(
    hdc: HDC,
    left: i32,
    top: i32,
    width: i32,
    scale: f32,
    palette: &UiPalette,
    strs: &Strings,
    in_peak: &[f32; NUM_CHANNELS],
    out_peak: &[f32; NUM_CHANNELS],
    in_rms: &[f32; NUM_CHANNELS],
    out_rms: &[f32; NUM_CHANNELS],
    redirect_mix: f32,
    font_small: HFONT,
    font_mono: HFONT,
    font_mono_bold: HFONT,
) {
    let s = |v: i32| ((v as f32) * scale).round() as i32;

    let label_w = s(38);
    let badge_w = s(48);
    let db_w = s(50);
    let bar_x = left + label_w;
    let bar_w = (width - label_w - db_w - s(10)).max(s(80));
    let row_h = s(24);
    let row_gap = s(4);
    let group_gap = s(10);
    let bar_h = s(6);

    // Legend header
    draw_text_line(
        hdc,
        left + s(4),
        top,
        strs.col_ch,
        palette.text_muted,
        font_small,
    );

    let leg_y = top + s(4);
    fill_round_rect(
        hdc,
        RECT {
            left: bar_x,
            top: leg_y,
            right: bar_x + s(8),
            bottom: leg_y + s(6),
        },
        s(2),
        palette.cyan,
        None,
    );
    draw_text_line(
        hdc,
        bar_x + s(12),
        top,
        strs.legend_in,
        palette.text_muted,
        font_small,
    );

    let out_leg_x = bar_x + s(88);
    fill_round_rect(
        hdc,
        RECT {
            left: out_leg_x,
            top: leg_y,
            right: out_leg_x + s(8),
            bottom: leg_y + s(6),
        },
        s(2),
        palette.emerald,
        None,
    );
    draw_text_line(
        hdc,
        out_leg_x + s(12),
        top,
        strs.legend_out,
        palette.text_muted,
        font_small,
    );

    draw_text_right(
        hdc,
        left + width - s(4),
        top,
        strs.col_out_db,
        palette.text_muted,
        font_small,
    );

    let rows_top = top + s(18);
    let redirecting = redirect_mix > 0.5;
    let peak_in_color = palette.peak_tick;
    let peak_out_color = palette.peak_tick;

    for ch in 0..NUM_CHANNELS {
        let extra = if ch >= 4 { group_gap } else { 0 };
        if ch == 4 {
            // Subtle divider label between Front (FL..LFE) and Surround (RL..SR)
            let sep_y = rows_top + 4 * (row_h + row_gap) + s(1);
            let pen = CreatePen(PS_SOLID, 1, palette.border_default);
            let old_p = SelectObject(hdc, pen);
            MoveToEx(hdc, left + s(4), sep_y + s(2), core::ptr::null_mut());
            LineTo(hdc, left + width - s(4), sep_y + s(2));
            SelectObject(hdc, old_p);
            DeleteObject(pen);
        }

        let ry = rows_top + (ch as i32) * (row_h + row_gap) + extra;
        let row_rect = RECT {
            left,
            top: ry,
            right: left + width,
            bottom: ry + row_h,
        };
        let is_surround = ch >= 4;
        let is_redirect_active = redirecting
            && ((ch == 4 && in_peak[4] > 2.5e-4)
                || (ch == 5 && in_peak[5] > 2.5e-4)
                || (ch == 6 && in_peak[4] > 2.5e-4)
                || (ch == 7 && in_peak[5] > 2.5e-4));

        let row_bg = if is_redirect_active {
            palette.pill_bg(palette.card_bg, palette.emerald)
        } else if is_surround {
            palette.sub_card_bg
        } else {
            palette.card_bg
        };
        let row_border = if is_redirect_active {
            Some(palette.pill_border(palette.card_bg, palette.emerald))
        } else {
            Some(palette.border_default)
        };
        fill_round_rect(hdc, row_rect, s(6), row_bg, row_border);

        let name_color = if is_redirect_active {
            palette.emerald_badge_text
        } else if is_surround {
            palette.text_secondary
        } else {
            palette.text_primary
        };
        draw_text_line(
            hdc,
            left + s(8),
            ry + s(5),
            CHANNEL_NAMES[ch],
            name_color,
            font_mono_bold,
        );

        let actual_bar_w = if ch >= 4 && is_redirect_active {
            bar_w - badge_w
        } else {
            bar_w
        };

        draw_meter_strip(
            hdc,
            bar_x,
            ry + s(5),
            actual_bar_w,
            bar_h,
            norm_db(in_rms[ch]),
            norm_db(in_peak[ch]),
            palette.meter_in_fill,
            peak_in_color,
            palette.rose,
            palette.meter_track,
        );
        draw_meter_strip(
            hdc,
            bar_x,
            ry + s(13),
            actual_bar_w,
            bar_h,
            norm_db(out_rms[ch]),
            norm_db(out_peak[ch]),
            palette.meter_out_fill,
            peak_out_color,
            palette.rose,
            palette.meter_track,
        );

        if ch >= 4 && is_redirect_active {
            let tag = match ch {
                4 => "RL→SL",
                5 => "RR→SR",
                6 => "← RL",
                _ => "← RR",
            };
            let tag_rect = RECT {
                left: bar_x + actual_bar_w + s(4),
                top: ry + s(5),
                right: bar_x + bar_w,
                bottom: ry + row_h - s(5),
            };
            fill_round_rect(
                hdc,
                tag_rect,
                s(4),
                palette.pill_bg(row_bg, palette.emerald),
                Some(palette.pill_border(row_bg, palette.emerald)),
            );
            draw_text_centered(
                hdc,
                tag_rect,
                tag,
                palette.emerald_badge_text,
                font_mono_bold,
            );
        }

        let db_str = format_db(out_peak[ch]);
        draw_text_right(
            hdc,
            left + width - s(7),
            ry + s(6),
            &db_str,
            if out_peak[ch] > 2.5e-4 {
                palette.text_secondary
            } else {
                palette.text_muted
            },
            font_mono,
        );
    }
}
