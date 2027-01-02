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

/// Solid / Rust-PP palette tokens from `ja-ui-design-system` with WCAG-verified contrast.
#[derive(Clone, Copy, Debug)]
pub struct UiPalette {
    pub is_dark: bool,
    pub bg_canvas: u32,
    pub header_bg: u32,
    pub card_bg: u32,
    pub sub_card_bg: u32,
    pub card_hover_bg: u32,
    pub meter_track: u32,
    pub meter_in_fill: u32,
    pub meter_out_fill: u32,
    pub border_default: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub primary: u32,
    pub cyan: u32,
    pub emerald: u32,
    pub emerald_badge_text: u32,
    pub auto_btn_fill: u32,
    pub peak_tick: u32,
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
            meter_in_fill: rgb(0x02, 0x84, 0xC7), // >= 4.10:1 vs white peak tick
            meter_out_fill: rgb(0x05, 0x96, 0x69), // >= 3.77:1 vs white peak tick
            border_default: rgb(0x26, 0x35, 0x4D),
            text_primary: rgb(0xF8, 0xFA, 0xFC),
            text_secondary: rgb(0xCB, 0xD5, 0xE1),
            text_muted: rgb(0x94, 0xA3, 0xB8),
            primary: rgb(0x00, 0x66, 0xFF),
            cyan: rgb(0x38, 0xBD, 0xF8),
            emerald: rgb(0x34, 0xD3, 0x99),
            emerald_badge_text: rgb(0x6E, 0xE7, 0xB7),
            auto_btn_fill: rgb(0x34, 0xD3, 0x99),
            peak_tick: rgb(0xFF, 0xFF, 0xFF),
            amber: rgb(0xFB, 0xBF, 0x24),
            rose: rgb(0xFB, 0x71, 0x85),
            purple: rgb(0xC0, 0x84, 0xFC),
            idle_neutral: rgb(0x94, 0xA3, 0xB8),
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
            meter_in_fill: rgb(0x02, 0x84, 0xC7), // >= 4.18:1 vs dark peak tick
            meter_out_fill: rgb(0x05, 0x96, 0x69), // >= 4.55:1 vs dark peak tick
            border_default: rgb(0xCB, 0xD5, 0xE1),
            text_primary: rgb(0x0F, 0x17, 0x2A),
            text_secondary: rgb(0x33, 0x41, 0x55),
            text_muted: rgb(0x47, 0x55, 0x69),
            primary: rgb(0x00, 0x66, 0xFF),
            cyan: rgb(0x02, 0x84, 0xC7),
            emerald: rgb(0x05, 0x96, 0x69),
            emerald_badge_text: rgb(0x06, 0x5F, 0x46),
            auto_btn_fill: rgb(0x04, 0x78, 0x57), // >= 5.48:1 with white text
            peak_tick: rgb(0x0F, 0x17, 0x2A),     // high contrast on both filled bar & track
            amber: rgb(0xB4, 0x53, 0x09),
            rose: rgb(0xBE, 0x12, 0x3C),
            purple: rgb(0x6D, 0x28, 0xD9),
            idle_neutral: rgb(0x47, 0x55, 0x69),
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
            ControlMode::Auto => self.auto_btn_fill,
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
            ActiveState::Auto51Redirect => self.emerald_badge_text,
            // One color for everything that plays on its own or on all speakers; green means
            // redirected.
            ActiveState::Auto51Native | ActiveState::Auto71Latched | ActiveState::Stereo20Upmix => {
                self.cyan
            }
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

    /// Chooses WCAG-compliant button text color for active mode buttons.
    /// Dark theme uses dark ink (`#0B1120`) on bright pastel accents (emerald, cyan, amber, purple, rose).
    pub fn active_button_text(&self, _accent: u32) -> u32 {
        if self.is_dark {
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

            // Active mode buttons (all 4 modes) must be >= 4.5:1
            for mode in [
                ControlMode::Auto,
                ControlMode::Force71Native,
                ControlMode::Force51ToSide,
                ControlMode::Bypass,
            ] {
                let bg = p.mode_accent(mode);
                let fg = p.active_button_text(bg);
                let c = contrast_ratio(fg, bg);
                assert!(
                    c >= 4.5,
                    "{name} active button {mode:?} contrast {c:.2} < 4.5"
                );
            }

            // Redirect badge (RL->SL / RR->SR) text on actual tinted row/tag bg must be >= 4.5:1
            let row_bg = p.pill_bg(p.card_bg, p.emerald);
            let tag_bg = p.pill_bg(row_bg, p.emerald);
            let badge_c = contrast_ratio(p.emerald_badge_text, tag_bg);
            assert!(
                badge_c >= 4.5,
                "{name} redirect badge contrast {badge_c:.2} < 4.5"
            );

            // Peak tick must be clearly visible on empty track AND on filled meter bars (UI graphics >= 3.0:1)
            for (bar_name, bar_bg) in [
                ("track", p.meter_track),
                ("meter_in_fill", p.meter_in_fill),
                ("meter_out_fill", p.meter_out_fill),
            ] {
                let tick_c = contrast_ratio(p.peak_tick, bar_bg);
                assert!(
                    tick_c >= 3.0,
                    "{name} peak_tick on {bar_name} contrast {tick_c:.2} < 3.0"
                );
            }
        }
    }

    #[test]
    fn passed_through_sources_share_a_color_that_redirected_ones_do_not() {
        for p in [UiPalette::dark(), UiPalette::light()] {
            let accent = |state| p.state_accent(true, state, ControlMode::Auto);
            let native_51 = accent(ActiveState::Auto51Native);
            assert_eq!(native_51, accent(ActiveState::Auto71Latched));
            assert_ne!(native_51, accent(ActiveState::Auto51Redirect));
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
