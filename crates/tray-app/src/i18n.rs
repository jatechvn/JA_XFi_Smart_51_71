use xfi_shared_ipc::{ActiveState, ControlMode};

use crate::prefs::LangPref;

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Vi,
    Zh,
}

impl Lang {
    pub fn from_lang_id(lang_id: u16) -> Self {
        match lang_id & 0x03FF {
            0x2A => Self::Vi,
            0x04 => Self::Zh,
            _ => Self::En,
        }
    }

    pub fn detect_windows_lang() -> Self {
        Self::from_lang_id(unsafe { GetUserDefaultUILanguage() })
    }

    pub fn resolve(pref: LangPref) -> Self {
        match pref {
            LangPref::Auto => Self::detect_windows_lang(),
            LangPref::En => Self::En,
            LangPref::Vi => Self::Vi,
            LangPref::Zh => Self::Zh,
        }
    }

    pub fn ui_font_face(self) -> &'static str {
        match self {
            Self::Zh => "Microsoft YaHei UI",
            Self::En | Self::Vi => "Segoe UI",
        }
    }
}

pub struct Strings {
    pub col_ch: &'static str,
    pub legend_in: &'static str,
    pub legend_out: &'static str,
    pub col_out_db: &'static str,
    pub host_waiting: &'static str,
    pub host_live: &'static str,
    pub host_standby: &'static str,
    pub tip_waiting: &'static str,
    pub tip_standby: &'static str,
    pub mode_auto_menu: &'static str,
    pub mode_71_menu: &'static str,
    pub mode_51_menu: &'static str,
    pub mode_bypass_menu: &'static str,
    pub mode_auto_short: &'static str,
    pub mode_71_short: &'static str,
    pub mode_51_short: &'static str,
    pub mode_bypass_short: &'static str,
    pub state_idle: &'static str,
    pub state_standby: &'static str,
    pub state_stereo20: &'static str,
    pub state_stereo20_upmix: &'static str,
    pub state_auto51: &'static str,
    pub state_auto51_native: &'static str,
    pub state_auto71: &'static str,
    pub state_force71: &'static str,
    pub state_force51: &'static str,
    pub state_bypass: &'static str,
    pub menu_upmix: &'static str,
    pub upmix_btn: &'static str,
    pub upmix_active: &'static str,
    pub upmix_missing: &'static str,
    pub menu_unlatch: &'static str,
    pub menu_thresh: &'static str,
    pub menu_default_suffix: &'static str,
    pub menu_thresh_60: &'static str,
    pub menu_thresh_72: &'static str,
    pub menu_thresh_84: &'static str,
    pub menu_theme: &'static str,
    pub menu_theme_auto: &'static str,
    pub menu_theme_dark: &'static str,
    pub menu_theme_light: &'static str,
    pub menu_lang: &'static str,
    pub menu_lang_auto: &'static str,
    pub menu_show_popup: &'static str,
    pub menu_autostart: &'static str,
    pub menu_exit: &'static str,
    pub mix_prefix: &'static str,
    pub mix_unlatch_in: &'static str,
    pub mix_redirect_full: &'static str,
    pub mix_native_zero: &'static str,
    pub mix_fading: &'static str,
    pub unlatch_label: &'static str,
    pub save_failed_title: &'static str,
    pub save_failed_body: &'static str,
    pub menu_about: &'static str,
    pub about_summary_1: &'static str,
    pub about_summary_2: &'static str,
    pub about_author_label: &'static str,
    pub about_website_hint: &'static str,
    pub about_back_btn: &'static str,
}

impl Strings {
    pub fn mode_menu(&self, mode: ControlMode) -> &'static str {
        match mode {
            ControlMode::Auto => self.mode_auto_menu,
            ControlMode::Force71Native => self.mode_71_menu,
            ControlMode::Force51ToSide => self.mode_51_menu,
            ControlMode::Bypass => self.mode_bypass_menu,
        }
    }

    pub fn mode_short(&self, mode: ControlMode) -> &'static str {
        match mode {
            ControlMode::Auto => self.mode_auto_short,
            ControlMode::Force71Native => self.mode_71_short,
            ControlMode::Force51ToSide => self.mode_51_short,
            ControlMode::Bypass => self.mode_bypass_short,
        }
    }

    pub fn state_badge(&self, live: bool, state: ActiveState, mode: ControlMode) -> &'static str {
        if mode == ControlMode::Bypass {
            return self.state_bypass;
        }
        if !live {
            return self.state_standby;
        }
        match state {
            ActiveState::Idle => self.state_idle,
            ActiveState::Stereo20 => self.state_stereo20,
            ActiveState::Stereo20Upmix => self.state_stereo20_upmix,
            ActiveState::Auto51Redirect => self.state_auto51,
            ActiveState::Auto51Native => self.state_auto51_native,
            ActiveState::Auto71Latched => self.state_auto71,
            ActiveState::Force71 => self.state_force71,
            ActiveState::Force51ToSide => self.state_force51,
            ActiveState::Bypass => self.state_bypass,
        }
    }
}

const STR_EN: Strings = Strings {
    col_ch: "CH",
    legend_in: "IN",
    legend_out: "OUT",
    col_out_db: "OUT dB",
    host_waiting: "Waiting for audiodg.exe...",
    host_live: "Live",
    host_standby: "Standby",
    tip_waiting: "Waiting Audio",
    tip_standby: "Standby",
    mode_auto_menu: "Auto (Smart)",
    mode_71_menu: "Force 7.1 Native",
    mode_51_menu: "Force 5.1 → Side",
    mode_bypass_menu: "Bypass (Temporary)",
    mode_auto_short: "Auto",
    mode_71_short: "7.1 Native",
    mode_51_short: "5.1 → Side",
    mode_bypass_short: "Bypass",
    state_idle: "Idle",
    state_standby: "Standby",
    state_stereo20: "2.0 Stereo",
    state_stereo20_upmix: "2.0 → 7.1",
    state_auto51: "Auto 5.1→Side",
    state_auto51_native: "Auto 5.1 Native",
    state_auto71: "Auto 7.1 Native",
    state_force71: "Force 7.1",
    state_force51: "Force 5.1→Side",
    state_bypass: "Bypass",
    menu_upmix: "Play 2.0 on all 7.1 speakers (CMSS-3D)",
    upmix_btn: "2.0 → 7.1",
    upmix_active: "2.0 on all speakers via CMSS-3D (about 45 ms later)",
    upmix_missing: "CMSS-3D not available",
    menu_unlatch: "Unlatch silence timeout",
    menu_thresh: "Activity threshold",
    menu_default_suffix: " (Default)",
    menu_thresh_60: "-60 dBFS (Less sensitive)",
    menu_thresh_72: "-72 dBFS (Default)",
    menu_thresh_84: "-84 dBFS (Very sensitive)",
    menu_theme: "Theme",
    menu_theme_auto: "Auto (Windows)",
    menu_theme_dark: "Dark",
    menu_theme_light: "Light",
    menu_lang: "Language",
    menu_lang_auto: "Auto (Windows)",
    menu_show_popup: "Open 8-channel monitor",
    menu_autostart: "Start with Windows",
    menu_exit: "Exit Tray (keep audio plugin)",
    mix_prefix: "Redirect Mix",
    mix_unlatch_in: "Unlatch in",
    mix_redirect_full: "Redirect Mix: 100% (5.1 RL/RR → SL/SR)",
    mix_native_zero: "Redirect Mix: 0% (channels unchanged)",
    mix_fading: "Crossfading",
    unlatch_label: "Unlatch timeout:",
    save_failed_title: "Setting not changed",
    save_failed_body:
        "config.ini could not be read or saved. Close any program using it, then try again.",
    menu_about: "About",
    about_summary_1: "Smart 5.1 Legacy (RL/RR → SL/SR) ↔ 7.1 Native router",
    about_summary_2: "for Creative SB X-Fi via Equalizer APO VST 2.4 (0 ms).",
    about_author_label: "Author: JA-Tech (jatechvn)",
    about_website_hint: "Open website",
    about_back_btn: "← Back to 8ch monitor",
};

const STR_VI: Strings = Strings {
    col_ch: "KÊNH",
    legend_in: "IN (Trước)",
    legend_out: "OUT (Sau)",
    col_out_db: "OUT dB",
    host_waiting: "Chờ audiodg.exe khởi tạo...",
    host_live: "Live",
    host_standby: "Standby",
    tip_waiting: "Chờ Audio",
    tip_standby: "Standby",
    mode_auto_menu: "Auto (Thông minh)",
    mode_71_menu: "Force 7.1 Native",
    mode_51_menu: "Force 5.1 → Side",
    mode_bypass_menu: "Bypass (Tắt tạm)",
    mode_auto_short: "Auto",
    mode_71_short: "7.1 Native",
    mode_51_short: "5.1 → Side",
    mode_bypass_short: "Bypass",
    state_idle: "Idle",
    state_standby: "Standby",
    state_stereo20: "2.0 Stereo",
    state_stereo20_upmix: "2.0 → 7.1",
    state_auto51: "Auto 5.1→Side",
    state_auto51_native: "Auto 5.1 Native",
    state_auto71: "Auto 7.1 Native",
    state_force71: "Force 7.1",
    state_force51: "Force 5.1→Side",
    state_bypass: "Bypass",
    menu_upmix: "Phát nhạc 2.0 ra đủ loa 7.1 (CMSS-3D)",
    upmix_btn: "2.0 → 7.1",
    upmix_active: "Nhạc 2.0 ra đủ loa qua CMSS-3D (trễ khoảng 45 ms)",
    upmix_missing: "Không dùng được CMSS-3D",
    menu_unlatch: "Thời gian nhả chốt im lặng",
    menu_thresh: "Ngưỡng phát hiện tín hiệu",
    menu_default_suffix: " (Mặc định)",
    menu_thresh_60: "-60 dBFS (Ít nhạy)",
    menu_thresh_72: "-72 dBFS (Mặc định)",
    menu_thresh_84: "-84 dBFS (Rất nhạy)",
    menu_theme: "Giao diện",
    menu_theme_auto: "Tự động (Windows)",
    menu_theme_dark: "Tối (Dark)",
    menu_theme_light: "Sáng (Light)",
    menu_lang: "Ngôn ngữ",
    menu_lang_auto: "Tự động (Windows)",
    menu_show_popup: "Mở bảng theo dõi 8 kênh",
    menu_autostart: "Khởi động cùng Windows",
    menu_exit: "Thoát Tray (giữ plugin âm thanh)",
    mix_prefix: "Tỷ lệ chuyển hướng",
    mix_unlatch_in: "Nhả chốt sau",
    mix_redirect_full: "Tỷ lệ chuyển hướng: 100% (5.1 RL/RR → SL/SR)",
    mix_native_zero: "Tỷ lệ chuyển hướng: 0% (giữ nguyên các kênh)",
    mix_fading: "Đang chuyển mượt",
    unlatch_label: "Nhả chốt (im lặng):",
    save_failed_title: "Chưa đổi được thiết lập",
    save_failed_body:
        "Không đọc hoặc lưu được config.ini. Hãy đóng chương trình đang dùng file này rồi thử lại.",
    menu_about: "Giới thiệu",
    about_summary_1: "Bộ định tuyến 5.1 Legacy (RL/RR → SL/SR) ↔ 7.1 Native",
    about_summary_2: "cho Creative SB X-Fi qua Equalizer APO VST 2.4 (0 ms).",
    about_author_label: "Tác giả: JA-Tech (jatechvn)",
    about_website_hint: "Mở trang web",
    about_back_btn: "← Quay lại bảng 8 kênh",
};

const STR_ZH: Strings = Strings {
    col_ch: "声道",
    legend_in: "输入 IN",
    legend_out: "输出 OUT",
    col_out_db: "输出 dB",
    host_waiting: "等待 audiodg.exe 启动...",
    host_live: "运行中",
    host_standby: "待机",
    tip_waiting: "等待音频",
    tip_standby: "待机",
    mode_auto_menu: "自动 (智能)",
    mode_71_menu: "强制 7.1 原生",
    mode_51_menu: "强制 5.1 → 侧环绕",
    mode_bypass_menu: "直通 (Bypass)",
    mode_auto_short: "自动",
    mode_71_short: "7.1 原生",
    mode_51_short: "5.1→侧置",
    mode_bypass_short: "直通",
    state_idle: "空闲",
    state_standby: "待机",
    state_stereo20: "2.0 立体声",
    state_stereo20_upmix: "2.0 → 7.1",
    state_auto51: "自动 5.1→侧置",
    state_auto51_native: "自动 5.1 原生",
    state_auto71: "自动 7.1 原生",
    state_force71: "强制 7.1",
    state_force51: "强制 5.1→侧置",
    state_bypass: "直通",
    menu_upmix: "2.0 音乐使用全部 7.1 扬声器 (CMSS-3D)",
    upmix_btn: "2.0 → 7.1",
    upmix_active: "2.0 经 CMSS-3D 输出到全部扬声器 (延迟约 45 ms)",
    upmix_missing: "CMSS-3D 不可用",
    menu_unlatch: "静音解锁延迟",
    menu_thresh: "信号检测阈值",
    menu_default_suffix: " (默认)",
    menu_thresh_60: "-60 dBFS (低灵敏)",
    menu_thresh_72: "-72 dBFS (默认)",
    menu_thresh_84: "-84 dBFS (高灵敏)",
    menu_theme: "主题外观",
    menu_theme_auto: "跟随系统 (Windows)",
    menu_theme_dark: "深色 (Dark)",
    menu_theme_light: "浅色 (Light)",
    menu_lang: "语言",
    menu_lang_auto: "跟随系统 (Windows)",
    menu_show_popup: "打开 8 声道监视器",
    menu_autostart: "开机自动启动",
    menu_exit: "退出托盘 (保留音频插件)",
    mix_prefix: "重定向混合",
    mix_unlatch_in: "解锁倒计时",
    mix_redirect_full: "重定向混合: 100% (5.1 RL/RR → SL/SR)",
    mix_native_zero: "重定向混合: 0% (声道保持不变)",
    mix_fading: "平滑切换中",
    unlatch_label: "静音解锁:",
    save_failed_title: "设置未更改",
    save_failed_body: "无法读取或保存 config.ini。请关闭正在使用该文件的程序，然后重试。",
    menu_about: "关于",
    about_summary_1: "智能 5.1 传统 (RL/RR → SL/SR) ↔ 7.1 原生路由",
    about_summary_2: "适用于 Creative SB X-Fi (Equalizer APO VST 2.4, 0 ms)。",
    about_author_label: "作者: JA-Tech (jatechvn)",
    about_website_hint: "打开官网",
    about_back_btn: "← 返回 8 声道监视器",
};

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::En => &STR_EN,
        Lang::Vi => &STR_VI,
        Lang::Zh => &STR_ZH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passed_through_51_source_is_not_called_71_or_redirected() {
        for lang in [Lang::En, Lang::Vi, Lang::Zh] {
            let s = strings(lang);
            let label = |state| s.state_badge(true, state, ControlMode::Auto);
            let native_51 = label(ActiveState::Auto51Native);
            assert!(native_51.contains("5.1") && !native_51.contains('→'));
            assert!(label(ActiveState::Auto51Redirect).contains("5.1→"));
            assert!(label(ActiveState::Auto71Latched).contains("7.1"));
            // Shown for every source that passes through, so it must not name one.
            assert!(!s.mix_native_zero.contains("7.1") && !s.unlatch_label.contains("7.1"));
        }
    }

    #[test]
    fn langid_detection_and_tooltip_length_pass() {
        assert_eq!(Lang::from_lang_id(0x042A), Lang::Vi);
        assert_eq!(Lang::from_lang_id(0x0804), Lang::Zh);
        assert_eq!(Lang::from_lang_id(0x0404), Lang::Zh);
        assert_eq!(Lang::from_lang_id(0x0409), Lang::En);
        assert_eq!(Lang::from_lang_id(0x0411), Lang::En);

        for lang in [Lang::En, Lang::Vi, Lang::Zh] {
            let s = strings(lang);
            let all = [
                s.col_ch,
                s.legend_in,
                s.legend_out,
                s.col_out_db,
                s.host_waiting,
                s.host_live,
                s.host_standby,
                s.tip_waiting,
                s.tip_standby,
                s.mode_auto_menu,
                s.mode_71_menu,
                s.mode_51_menu,
                s.mode_bypass_menu,
                s.mode_auto_short,
                s.mode_71_short,
                s.mode_51_short,
                s.mode_bypass_short,
                s.state_idle,
                s.state_standby,
                s.state_stereo20,
                s.state_stereo20_upmix,
                s.menu_upmix,
                s.upmix_btn,
                s.upmix_active,
                s.upmix_missing,
                s.state_auto51,
                s.state_auto51_native,
                s.state_auto71,
                s.state_force71,
                s.state_force51,
                s.state_bypass,
                s.menu_unlatch,
                s.menu_thresh,
                s.menu_default_suffix,
                s.menu_thresh_60,
                s.menu_thresh_72,
                s.menu_thresh_84,
                s.menu_theme,
                s.menu_theme_auto,
                s.menu_theme_dark,
                s.menu_theme_light,
                s.menu_lang,
                s.menu_lang_auto,
                s.menu_show_popup,
                s.menu_autostart,
                s.menu_exit,
                s.mix_prefix,
                s.mix_unlatch_in,
                s.mix_redirect_full,
                s.mix_native_zero,
                s.mix_fading,
                s.unlatch_label,
                s.save_failed_title,
                s.save_failed_body,
                s.menu_about,
                s.about_summary_1,
                s.about_summary_2,
                s.about_author_label,
                s.about_website_hint,
                s.about_back_btn,
            ];
            for item in all {
                assert!(!item.is_empty(), "empty string in {lang:?}");
            }

            for state in [s.state_auto51, s.state_auto51_native, s.state_auto71] {
                let max_tip = format!("X-Fi Smart 5.1/7.1 — {state} (384 kHz)");
                assert!(
                    max_tip.encode_utf16().count() < 127,
                    "tooltip too long for {lang:?}: {max_tip}"
                );
            }
        }
    }
}
