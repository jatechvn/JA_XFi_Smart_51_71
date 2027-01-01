use xfi_shared_ipc::{ActiveState, ControlMode};

/// Converts 8-bit RGB channels to Win32 `COLORREF` (`0x00BBGGRR`).
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Blends foreground COLORREF onto opaque background COLORREF with `alpha` in `[0.0, 1.0]`.
pub fn blend_opaque(bg: u32, fg: u32, alpha: f32) -> u32 {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    let br = (bg & 0xFF) as f32;
    let bg_ = ((bg >> 8) & 0xFF) as f32;
    let bb = ((bg >> 16) & 0xFF) as f32;
    let fr = (fg & 0xFF) as f32;
    let fg_ = ((fg >> 8) & 0xFF) as f32;
    let fb = ((fg >> 16) & 0xFF) as f32;
    rgb(
        (br * inv + fr * a).round().clamp(0.0, 255.0) as u8,
        (bg_ * inv + fg_ * a).round().clamp(0.0, 255.0) as u8,
        (bb * inv + fb * a).round().clamp(0.0, 255.0) as u8,
    )
}

/// Solid / Rust-PP palette tokens from `ja-ui-design-system`.
#[derive(Clone, Copy, Debug)]
pub struct UiPalette {
    pub is_dark: bool,
    pub bg_canvas: u32,
    pub header_bg: u32,
    pub card_bg: u32,
    pub sub_card_bg: u32,
    pub card_hover_bg: u32,
    pub meter_track: u32,
    pub border_default: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub primary: u32,
    pub cyan: u32,
    pub emerald: u32,
    pub amber: u32,
    pub rose: u32,
    pub purple: u32,
    pub idle_neutral: u32,
    pub pill_alpha: f32,
    pub pill_border_alpha: f32,
}

impl UiPalette {
    pub const fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: rgb(0x0B, 0x11, 0x20),
            header_bg: rgb(0x0F, 0x17, 0x2A),
            card_bg: rgb(0x16, 0x20, 0x32),
            sub_card_bg: rgb(0x0F, 0x17, 0x2A),
            card_hover_bg: rgb(0x1E, 0x29, 0x3B),
            meter_track: rgb(0x0A, 0x0F, 0x1C),
            border_default: rgb(0x26, 0x35, 0x4D),
            text_primary: rgb(0xF8, 0xFA, 0xFC),
            text_secondary: rgb(0xCB, 0xD5, 0xE1),
            text_muted: rgb(0x94, 0xA3, 0xB8),
            primary: rgb(0x00, 0x66, 0xFF),
            cyan: rgb(0x38, 0xBD, 0xF8),
            emerald: rgb(0x34, 0xD3, 0x99),
            amber: rgb(0xFB, 0xBF, 0x24),
            rose: rgb(0xFB, 0x71, 0x85),
            purple: rgb(0xC0, 0x84, 0xFC),
            idle_neutral: rgb(0x64, 0x74, 0x8B),
            pill_alpha: 0.16,
            pill_border_alpha: 0.42,
        }
    }

    pub const fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: rgb(0xF1, 0xF5, 0xF9),
            header_bg: rgb(0xFF, 0xFF, 0xFF),
            card_bg: rgb(0xFF, 0xFF, 0xFF),
            sub_card_bg: rgb(0xF8, 0xFA, 0xFC),
            card_hover_bg: rgb(0xE2, 0xE8, 0xF0),
            meter_track: rgb(0xE2, 0xE8, 0xF0),
            border_default: rgb(0xCB, 0xD5, 0xE1),
            text_primary: rgb(0x0F, 0x17, 0x2A),
            text_secondary: rgb(0x33, 0x41, 0x55),
            text_muted: rgb(0x64, 0x74, 0x8B),
            primary: rgb(0x00, 0x66, 0xFF),
            cyan: rgb(0x02, 0x84, 0xC7),
            emerald: rgb(0x05, 0x96, 0x69),
            amber: rgb(0xB4, 0x53, 0x09),
            rose: rgb(0xE1, 0x1D, 0x48),
            purple: rgb(0x7C, 0x3A, 0xED),
            idle_neutral: rgb(0x64, 0x74, 0x8B),
            pill_alpha: 0.10,
            pill_border_alpha: 0.35,
        }
    }

    pub const fn for_dark(is_dark: bool) -> Self {
        if is_dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn mode_accent(&self, mode: ControlMode) -> u32 {
        match mode {
            ControlMode::Auto => self.emerald,
            ControlMode::Force71Native => self.purple,
            ControlMode::Force51ToSide => self.amber,
            ControlMode::Bypass => self.rose,
        }
    }

    pub fn state_accent(&self, live: bool, state: ActiveState, mode: ControlMode) -> u32 {
        if mode == ControlMode::Bypass {
            return self.rose;
        }
        if !live {
            return self.idle_neutral;
        }
        match state {
            ActiveState::Idle => self.idle_neutral,
            ActiveState::Stereo20 => self.primary,
            ActiveState::Auto51Redirect => self.emerald,
            ActiveState::Auto71Latched => self.cyan,
            ActiveState::Force71 => self.purple,
            ActiveState::Force51ToSide => self.amber,
            ActiveState::Bypass => self.rose,
        }
    }

    pub fn pill_bg(&self, bg: u32, accent: u32) -> u32 {
        blend_opaque(bg, accent, self.pill_alpha)
    }

    pub fn pill_border(&self, bg: u32, accent: u32) -> u32 {
        blend_opaque(bg, accent, self.pill_border_alpha)
    }

    pub fn active_button_text(&self, accent: u32) -> u32 {
        if self.is_dark && (accent == self.amber || accent == self.cyan || accent == self.emerald) {
            rgb(0x0B, 0x11, 0x20)
        } else {
            rgb(0xFF, 0xFF, 0xFF)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srgb_to_linear(c: u32) -> f64 {
        let s = (c as f64) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }

    fn rel_luminance(color: u32) -> f64 {
        let r = srgb_to_linear(color & 0xFF);
        let g = srgb_to_linear((color >> 8) & 0xFF);
        let b = srgb_to_linear((color >> 16) & 0xFF);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast_ratio(a: u32, b: u32) -> f64 {
        let la = rel_luminance(a);
        let lb = rel_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn wcag_contrast_dark_and_light_pass() {
        for (name, p) in [("dark", UiPalette::dark()), ("light", UiPalette::light())] {
            for (bg_name, bg) in [
                ("bg_canvas", p.bg_canvas),
                ("header_bg", p.header_bg),
                ("card_bg", p.card_bg),
                ("sub_card_bg", p.sub_card_bg),
            ] {
                let c_pri = contrast_ratio(p.text_primary, bg);
                let c_sec = contrast_ratio(p.text_secondary, bg);
                assert!(
                    c_pri >= 7.0,
                    "{name}/{bg_name} text_primary contrast {c_pri:.2} < 7.0"
                );
                assert!(
                    c_sec >= 4.5,
                    "{name}/{bg_name} text_secondary contrast {c_sec:.2} < 4.5"
                );
            }
        }
    }

    #[test]
    fn blend_opaque_bounds() {
        let bg = rgb(0x10, 0x20, 0x30);
        let fg = rgb(0xF0, 0xE0, 0xD0);
        assert_eq!(blend_opaque(bg, fg, 0.0), bg);
        assert_eq!(blend_opaque(bg, fg, 1.0), fg);
    }
}
