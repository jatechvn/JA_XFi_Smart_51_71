use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    CreatePen, CreateSolidBrush, DeleteObject, MoveToEx, LineTo, RoundRect, SelectObject,
    SetBkMode, SetTextColor, TextOutW, HDC, HFONT, PS_SOLID, TRANSPARENT,
};
use xfi_shared_ipc::{linear_to_db, CHANNEL_NAMES, NUM_CHANNELS};

pub const MIN_DB: f32 = -72.0;
pub const MAX_DB: f32 = 0.0;

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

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
            format!("{:+.0} dB", db).replace("+", "")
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

pub unsafe fn draw_text_line(hdc: HDC, x: i32, y: i32, text: &str, color: u32, font: HFONT) {
    let old_f = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    let w: Vec<u16> = text.encode_utf16().collect();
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
        let bar_c = if rms_norm > 0.96 { rgb(239, 68, 68) } else { fill_color };
        fill_round_rect(hdc, bar, (h / 2).max(2), bar_c, None);
    }

    if peak_norm > 0.015 {
        let px = x + ((w as f32) * peak_norm.clamp(0.0, 1.0)).round() as i32;
        let px_clamped = px.clamp(x + 1, x + w - 1);
        let pen = CreatePen(PS_SOLID, 2, if peak_norm > 0.97 { rgb(248, 113, 113) } else { peak_color });
        let old_p = SelectObject(hdc, pen);
        MoveToEx(hdc, px_clamped, y, ptr_null_mut());
        LineTo(hdc, px_clamped, y + h);
        SelectObject(hdc, old_p);
        DeleteObject(pen);
    }
}

#[inline]
fn ptr_null_mut<T>() -> *mut T {
    core::ptr::null_mut()
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_channel_meters(
    hdc: HDC,
    left: i32,
    top: i32,
    width: i32,
    scale: f32,
    in_peak: &[f32; NUM_CHANNELS],
    out_peak: &[f32; NUM_CHANNELS],
    in_rms: &[f32; NUM_CHANNELS],
    out_rms: &[f32; NUM_CHANNELS],
    redirect_mix: f32,
    font_label: HFONT,
    font_small: HFONT,
) {
    let s = |v: i32| ((v as f32) * scale).round() as i32;

    let label_w = s(36);
    let badge_w = s(48);
    let db_w = s(46);
    let bar_x = left + label_w;
    let bar_w = (width - label_w - db_w - s(6)).max(s(80));
    let row_h = s(24);
    let row_gap = s(4);
    let bar_h = s(7);

    // Legend header row
    draw_text_line(hdc, left, top, "KÊNH", rgb(138, 148, 166), font_small);
    draw_text_line(hdc, bar_x, top, "■ IN (Trước)   ■ OUT (Sau)", rgb(138, 148, 166), font_small);
    draw_text_line(hdc, bar_x + bar_w + s(8), top, "OUT dB", rgb(138, 148, 166), font_small);

    let rows_top = top + s(16);
    let redirecting = redirect_mix > 0.5;

    for ch in 0..NUM_CHANNELS {
        let ry = rows_top + (ch as i32) * (row_h + row_gap);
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
            rgb(26, 40, 38)
        } else if is_surround {
            rgb(31, 35, 44)
        } else {
            rgb(27, 30, 37)
        };
        let row_border = if is_redirect_active {
            Some(rgb(16, 185, 129))
        } else {
            None
        };
        fill_round_rect(hdc, row_rect, s(6), row_bg, row_border);

        let name_color = if is_redirect_active {
            rgb(52, 211, 153)
        } else if is_surround {
            rgb(203, 213, 225)
        } else {
            rgb(226, 232, 240)
        };
        draw_text_line(hdc, left + s(7), ry + s(4), CHANNEL_NAMES[ch], name_color, font_label);

        let in_r = norm_db(in_rms[ch]);
        let in_p = norm_db(in_peak[ch]);
        let out_r = norm_db(out_rms[ch]);
        let out_p = norm_db(out_peak[ch]);

        // Small routing tag inside right edge of surround row when redirecting
        let actual_bar_w = if ch >= 4 && is_redirect_active {
            bar_w - badge_w
        } else {
            bar_w
        };

        draw_meter_strip(
            hdc,
            bar_x,
            ry + s(4),
            actual_bar_w,
            bar_h,
            in_r,
            in_p,
            rgb(56, 189, 248), // sky blue IN
            rgb(186, 230, 253),
            rgb(18, 21, 27),
        );
        draw_meter_strip(
            hdc,
            bar_x,
            ry + s(13),
            actual_bar_w,
            bar_h,
            out_r,
            out_p,
            if ch >= 6 && redirecting {
                rgb(16, 185, 129) // emerald redirected Side OUT
            } else {
                rgb(52, 211, 153)
            },
            rgb(209, 250, 229),
            rgb(18, 21, 27),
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
            fill_round_rect(hdc, tag_rect, s(4), rgb(16, 108, 78), None);
            draw_text_line(hdc, tag_rect.left + s(4), tag_rect.top, tag, rgb(220, 252, 231), font_small);
        }

        let db_str = format_db(out_peak[ch]);
        draw_text_line(
            hdc,
            bar_x + bar_w + s(8),
            ry + s(5),
            &db_str,
            rgb(176, 186, 202),
            font_small,
        );
    }
}
