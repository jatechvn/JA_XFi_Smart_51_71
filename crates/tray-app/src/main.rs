#![windows_subsystem = "windows"]

mod autostart;
mod i18n;
mod meter;
mod popup;
mod prefs;
mod theme;
mod tray;

use core::cell::RefCell;
use core::mem::size_of;
use core::ptr;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetClientRect,
    GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW, LoadImageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, GWLP_USERDATA, IDC_ARROW,
    IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MB_ICONWARNING, MSG, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_HIDE, SW_SHOWNORMAL, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY,
    WM_DPICHANGED, WM_ENDSESSION, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_THEMECHANGED, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use xfi_shared_ipc::config::{PersistedConfig, CONFIG_PATH};
use xfi_shared_ipc::shm::ShmClient;
use xfi_shared_ipc::{ControlMode, ControlState, SharedState, TelemetrySnapshot, NUM_CHANNELS};

use i18n::{strings, Lang};
use popup::{
    apply_win11_style, paint_popup, position_bottom_right, HitTarget, PopupLayout, UiFonts,
    WEBSITE_URL,
};
use prefs::{
    windows_apps_use_light_theme, windows_system_uses_light_theme, LangPref, ThemePref, UiPrefs,
};
use theme::UiPalette;
use tray::{
    show_context_menu, IconKind, TrayIcon, IDM_ABOUT, IDM_AUTOSTART, IDM_EXIT, IDM_LANG_AUTO,
    IDM_LANG_EN, IDM_LANG_VI, IDM_LANG_ZH, IDM_MODE_AUTO, IDM_MODE_BYPASS, IDM_MODE_FORCE_51,
    IDM_MODE_FORCE_71, IDM_SHOW_POPUP, IDM_THEME_AUTO, IDM_THEME_DARK, IDM_THEME_LIGHT,
    IDM_THRESH_60, IDM_THRESH_72, IDM_THRESH_84, IDM_UNLATCH_1500, IDM_UNLATCH_2500,
    IDM_UNLATCH_5000, IDM_UPMIX, WM_TRAYICON,
};

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(u_type: u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const core::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut core::ffi::c_void;
    fn CloseHandle(h_object: *mut core::ffi::c_void) -> i32;
}

const WINDOW_CLASS: &str = "JA_XFi_Smart_51_71_Popup";
const MUTEX_NAME: &str = "Local\\JA_XFi_Smart_51_71_Tray_Mutex";
const WM_APP_SHOW_POPUP: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;

const TIMER_POLL_ID: usize = 1;
const POLL_FAST_MS: u32 = 33; // ~30 FPS when popup is visible
const POLL_SLOW_MS: u32 = 300; // ~0.0% CPU when hidden
const HEARTBEAT_STALE_MS: u64 = 600;
const RECONNECT_MS: u64 = 1000;
const GLOBAL_UPGRADE_MS: u64 = 2000;
const THEME_POLL_MS: u64 = 2000;
const IDI_APP_ICON: usize = 1;

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn lparam_is_immersive_color_set(lp: LPARAM) -> bool {
    if lp == 0 {
        return true;
    }
    unsafe {
        let p = lp as *const u16;
        let mut len = 0usize;
        while len < 64 && *p.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(core::slice::from_raw_parts(p, len));
        s.eq_ignore_ascii_case("ImmersiveColorSet")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlPatch {
    Mode(ControlMode),
    UnlatchMs(u32),
    ThresholdDbX10(i32),
    StereoUpmix(bool),
}

impl ControlPatch {
    /// Changes only the field the user clicked.
    fn apply_to(self, current: PersistedConfig) -> PersistedConfig {
        match self {
            Self::Mode(mode) => PersistedConfig { mode, ..current },
            Self::UnlatchMs(unlatch_silence_ms) => PersistedConfig {
                unlatch_silence_ms,
                ..current
            },
            Self::ThresholdDbX10(threshold_db_x10) => PersistedConfig {
                threshold_db_x10,
                ..current
            },
            Self::StereoUpmix(stereo_upmix) => PersistedConfig {
                stereo_upmix,
                ..current
            },
        }
    }
}

fn control_to_config(control: ControlState) -> PersistedConfig {
    PersistedConfig {
        mode: control.mode,
        unlatch_silence_ms: control.unlatch_silence_ms,
        threshold_db_x10: control.threshold_db_x10,
        stereo_upmix: control.stereo_upmix,
    }
}

/// Saves the patched settings to `path`, then changes the live control if the
/// plugin is running. On error neither the file nor the live control changed.
fn save_and_apply_patch(
    path: &Path,
    live: Option<&SharedState>,
    patch: ControlPatch,
) -> io::Result<PersistedConfig> {
    let next = || {
        let current = match live {
            Some(state) => control_to_config(state.load_control()),
            None => PersistedConfig::load_for_edit(path)?,
        };
        Ok(patch.apply_to(current))
    };
    // CAS on the 64-bit control word, so concurrent updates to the other
    // fields survive.
    let apply = || {
        if let Some(state) = live {
            state.update_control(|control| {
                let cfg = patch.apply_to(control_to_config(control));
                ControlState {
                    mode: cfg.mode,
                    unlatch_silence_ms: cfg.unlatch_silence_ms,
                    threshold_db_x10: cfg.threshold_db_x10,
                    stereo_upmix: cfg.stereo_upmix,
                    ..control
                }
            });
        }
    };
    PersistedConfig::update_file(path, next, apply)
}

/// A block that is being written right now is skipped: the next poll shows it whole.
/// A publisher that stopped inside a block never finishes it, and then the settings
/// in the snapshot must still reach the screen.
fn is_worth_showing(snap: &TelemetrySnapshot, live: bool) -> bool {
    snap.is_complete || !live
}

/// Returns the mapping to switch to, if there is a better one than `current`.
/// Only the audio service creates the Global mapping, so it always wins over the
/// Local one of a test host.
fn better_mapping(
    current: Option<&ShmClient>,
    open_global: impl FnOnce() -> Option<ShmClient>,
) -> Option<ShmClient> {
    if current.is_some_and(ShmClient::is_global) {
        return None;
    }
    open_global()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct VisualSig {
    connected: bool,
    live: bool,
    mode: u32,
    state: u32,
    latched: bool,
    mix_pct: i32,
    sr: u32,
    unlatch_ms: u32,
    stereo_upmix: bool,
    upmix_status: u32,
    rem_tenths: u32,
    host_pid: u32,
    instances: u32,
    is_dark: bool,
    lang: Lang,
    about_open: bool,
}

struct AppState {
    hwnd: HWND,
    tray: TrayIcon,
    fonts: UiFonts,
    prefs: UiPrefs,
    is_dark: bool,
    taskbar_is_light: bool,
    lang: Lang,
    shm: Option<ShmClient>,
    cfg: PersistedConfig,
    snap: TelemetrySnapshot,
    live: bool,
    visible: bool,
    about_open: bool,
    tracking_mouse: bool,
    hover: HitTarget,
    last_heartbeat: u64,
    last_heartbeat_at: Instant,
    last_reconnect_at: Instant,
    last_global_check_at: Instant,
    last_theme_check_at: Instant,
    last_visual_sig: Option<VisualSig>,
    display_in_peak: [f32; NUM_CHANNELS],
    display_out_peak: [f32; NUM_CHANNELS],
    display_in_rms: [f32; NUM_CHANNELS],
    display_out_rms: [f32; NUM_CHANNELS],
    msg_taskbar_created: u32,
}

impl AppState {
    fn new(hwnd: HWND, msg_taskbar_created: u32) -> Self {
        let prefs = UiPrefs::load();
        let is_dark = prefs.theme.resolve_is_dark(windows_apps_use_light_theme());
        let taskbar_is_light = windows_system_uses_light_theme();
        let lang = Lang::resolve(prefs.lang);
        apply_win11_style(hwnd, is_dark);

        let mut cfg = PersistedConfig::load_default();
        let shm = ShmClient::try_open();
        let mut snap = TelemetrySnapshot {
            mode: cfg.mode,
            unlatch_silence_ms: cfg.unlatch_silence_ms,
            threshold_db_x10: cfg.threshold_db_x10,
            stereo_upmix: cfg.stereo_upmix,
            ..Default::default()
        };
        if let Some(c) = shm.as_ref() {
            // B3: adopt live control from SHM rather than overwriting it on connect
            snap = c.state().read_snapshot();
            cfg.mode = snap.mode;
            cfg.unlatch_silence_ms = snap.unlatch_silence_ms;
            cfg.threshold_db_x10 = snap.threshold_db_x10;
            cfg.stereo_upmix = snap.stereo_upmix;
        }
        let scale = window_scale(hwnd);
        let past = Instant::now() - Duration::from_secs(5);
        let mut s = Self {
            hwnd,
            tray: TrayIcon::new(hwnd),
            fonts: UiFonts::new(scale, lang),
            prefs,
            is_dark,
            taskbar_is_light,
            lang,
            shm,
            cfg,
            snap,
            live: false,
            visible: false,
            about_open: false,
            tracking_mouse: false,
            hover: HitTarget::None,
            last_heartbeat: 0,
            last_heartbeat_at: past,
            last_reconnect_at: past,
            last_global_check_at: past,
            last_theme_check_at: past,
            last_visual_sig: None,
            display_in_peak: [0.0; NUM_CHANNELS],
            display_out_peak: [0.0; NUM_CHANNELS],
            display_in_rms: [0.0; NUM_CHANNELS],
            display_out_rms: [0.0; NUM_CHANNELS],
            msg_taskbar_created,
        };
        s.update_tray();
        s
    }

    /// B3: adopts the live control of a new mapping, never overwrites it.
    fn connect(&mut self, client: ShmClient) {
        let snap = client.state().read_snapshot();
        self.cfg.mode = snap.mode;
        self.cfg.unlatch_silence_ms = snap.unlatch_silence_ms;
        self.cfg.threshold_db_x10 = snap.threshold_db_x10;
        self.cfg.stereo_upmix = snap.stereo_upmix;
        self.snap = snap;
        self.shm = Some(client);
        self.last_heartbeat = 0;
    }

    fn upgrade_to_global(&mut self) {
        if let Some(global) = better_mapping(self.shm.as_ref(), ShmClient::try_open_global) {
            self.connect(global);
        }
    }

    fn visual_sig(&self) -> VisualSig {
        VisualSig {
            connected: self.shm.is_some(),
            live: self.live,
            mode: self.snap.mode as u32,
            state: self.snap.active_state as u32,
            latched: self.snap.latched_71,
            mix_pct: (self.snap.redirect_mix * 100.0).round() as i32,
            sr: self.snap.sample_rate_hz,
            unlatch_ms: self.snap.unlatch_silence_ms,
            stereo_upmix: self.snap.stereo_upmix,
            upmix_status: self.snap.upmix_status as u32,
            rem_tenths: self.snap.unlatch_remaining_ms / 100,
            host_pid: self.snap.host_pid,
            instances: self.snap.active_instances,
            is_dark: self.is_dark,
            lang: self.lang,
            about_open: self.about_open,
        }
    }

    fn set_timer_mode(&self, fast: bool) {
        let interval = if fast { POLL_FAST_MS } else { POLL_SLOW_MS };
        unsafe {
            SetTimer(self.hwnd, TIMER_POLL_ID, interval, None);
        }
    }

    fn refresh_system_theme(&mut self) {
        let new_dark = self
            .prefs
            .theme
            .resolve_is_dark(windows_apps_use_light_theme());
        let new_tb_light = windows_system_uses_light_theme();
        let changed = new_dark != self.is_dark || new_tb_light != self.taskbar_is_light;
        self.is_dark = new_dark;
        self.taskbar_is_light = new_tb_light;
        if changed {
            apply_win11_style(self.hwnd, self.is_dark);
            self.update_tray();
            if self.visible {
                unsafe {
                    InvalidateRect(self.hwnd, ptr::null(), 0);
                }
            }
        }
    }

    fn set_theme_pref(&mut self, pref: ThemePref) {
        self.prefs.theme = pref;
        if !self.prefs.save() {
            unsafe {
                MessageBeep(MB_ICONWARNING);
            }
        }
        self.is_dark = pref.resolve_is_dark(windows_apps_use_light_theme());
        apply_win11_style(self.hwnd, self.is_dark);
        self.update_tray();
        if self.visible {
            unsafe {
                InvalidateRect(self.hwnd, ptr::null(), 0);
            }
        }
    }

    fn set_lang_pref(&mut self, pref: LangPref) {
        self.prefs.lang = pref;
        if !self.prefs.save() {
            unsafe {
                MessageBeep(MB_ICONWARNING);
            }
        }
        self.lang = Lang::resolve(pref);
        self.update_tray();
        if self.visible {
            unsafe {
                InvalidateRect(self.hwnd, ptr::null(), 0);
            }
        }
    }

    fn apply_patch(&mut self, patch: ControlPatch) {
        // Not left to the next poll: a change written to the Local mapping would
        // be undone when the poll adopts the older control of the Global one.
        self.upgrade_to_global();
        if self.shm.is_none() {
            self.shm = ShmClient::try_open();
        }
        let live = self.shm.as_ref().map(ShmClient::state);
        match save_and_apply_patch(Path::new(CONFIG_PATH), live, patch) {
            Ok(cfg) => self.cfg = cfg,
            Err(e) => {
                let strs = strings(self.lang);
                self.tray.show_warning(
                    strs.save_failed_title,
                    &format!("{}\n{e}", strs.save_failed_body),
                );
                unsafe {
                    MessageBeep(MB_ICONWARNING);
                }
            }
        }
        if let Some(c) = self.shm.as_ref() {
            self.snap = c.state().read_snapshot();
        } else {
            self.snap.mode = self.cfg.mode;
            self.snap.unlatch_silence_ms = self.cfg.unlatch_silence_ms;
            self.snap.threshold_db_x10 = self.cfg.threshold_db_x10;
            self.snap.stereo_upmix = self.cfg.stereo_upmix;
        }

        self.update_tray();
        self.last_visual_sig = Some(self.visual_sig());
        if self.visible {
            unsafe {
                InvalidateRect(self.hwnd, ptr::null(), 0);
            }
        }
    }

    fn toggle_upmix(&mut self) {
        self.apply_patch(ControlPatch::StereoUpmix(!self.snap.stereo_upmix));
    }

    fn poll_shm(&mut self) {
        let now = Instant::now();

        if self.prefs.theme == ThemePref::Auto
            && now.duration_since(self.last_theme_check_at) >= Duration::from_millis(THEME_POLL_MS)
        {
            self.last_theme_check_at = now;
            self.refresh_system_theme();
        }

        if let Some(c) = self.shm.as_ref() {
            if !c.is_global()
                && now.duration_since(self.last_global_check_at)
                    >= Duration::from_millis(GLOBAL_UPGRADE_MS)
            {
                self.last_global_check_at = now;
                self.upgrade_to_global();
            }
        } else if now.duration_since(self.last_reconnect_at) >= Duration::from_millis(RECONNECT_MS)
        {
            self.last_reconnect_at = now;
            if let Some(client) = ShmClient::try_open() {
                self.connect(client);
            }
        }

        if let Some(c) = self.shm.as_ref() {
            let snap = c.state().read_snapshot();
            if snap.heartbeat != self.last_heartbeat {
                self.last_heartbeat = snap.heartbeat;
                self.last_heartbeat_at = now;
                self.live = true;
            } else if now.duration_since(self.last_heartbeat_at)
                > Duration::from_millis(HEARTBEAT_STALE_MS)
            {
                self.live = false;
            }
            if is_worth_showing(&snap, self.live) {
                self.snap = snap;
            }
        } else {
            self.live = false;
            self.snap.mode = self.cfg.mode;
            self.snap.unlatch_silence_ms = self.cfg.unlatch_silence_ms;
            self.snap.threshold_db_x10 = self.cfg.threshold_db_x10;
            self.snap.stereo_upmix = self.cfg.stereo_upmix;
        }

        let mut meter_changed = false;
        let decay = if self.visible { 0.80 } else { 0.50 };
        for ch in 0..NUM_CHANNELS {
            if self.live {
                if self.display_in_peak[ch] != self.snap.in_peak[ch]
                    || self.display_out_peak[ch] != self.snap.out_peak[ch]
                    || self.display_in_rms[ch] != self.snap.in_rms[ch]
                    || self.display_out_rms[ch] != self.snap.out_rms[ch]
                {
                    meter_changed = true;
                }
                self.display_in_peak[ch] = self.snap.in_peak[ch];
                self.display_out_peak[ch] = self.snap.out_peak[ch];
                self.display_in_rms[ch] = self.snap.in_rms[ch];
                self.display_out_rms[ch] = self.snap.out_rms[ch];
            } else {
                let had_energy = self.display_in_peak[ch] > 0.0
                    || self.display_out_peak[ch] > 0.0
                    || self.display_in_rms[ch] > 0.0
                    || self.display_out_rms[ch] > 0.0;
                if had_energy {
                    meter_changed = true;
                    self.display_in_peak[ch] *= decay;
                    self.display_out_peak[ch] *= decay;
                    self.display_in_rms[ch] *= decay;
                    self.display_out_rms[ch] *= decay;
                    if self.display_in_peak[ch] < 1.0e-5 {
                        self.display_in_peak[ch] = 0.0;
                    }
                    if self.display_out_peak[ch] < 1.0e-5 {
                        self.display_out_peak[ch] = 0.0;
                    }
                    if self.display_in_rms[ch] < 1.0e-5 {
                        self.display_in_rms[ch] = 0.0;
                    }
                    if self.display_out_rms[ch] < 1.0e-5 {
                        self.display_out_rms[ch] = 0.0;
                    }
                }
            }
        }

        self.update_tray();
        let sig = self.visual_sig();
        let sig_changed = self.last_visual_sig != Some(sig);
        self.last_visual_sig = Some(sig);

        // Zero-repaint when idle & meters settled
        if self.visible && (meter_changed || sig_changed) {
            unsafe {
                InvalidateRect(self.hwnd, ptr::null(), 0);
            }
        }
    }

    fn update_tray(&mut self) {
        let strs = strings(self.lang);
        let kind = IconKind::from_state(self.live, self.snap.active_state, self.snap.mode);
        let tip = if self.shm.is_none() {
            format!(
                "X-Fi Smart 5.1/7.1 — {} ({})",
                strs.mode_short(self.snap.mode),
                strs.tip_waiting
            )
        } else if !self.live {
            format!(
                "X-Fi Smart 5.1/7.1 — {} ({})",
                strs.mode_short(self.snap.mode),
                strs.tip_standby
            )
        } else {
            format!(
                "X-Fi Smart 5.1/7.1 — {} ({:.0} kHz)",
                strs.state_badge(self.live, self.snap.active_state, self.snap.mode),
                (self.snap.sample_rate_hz as f32) / 1000.0
            )
        };
        self.tray.update(kind, self.taskbar_is_light, &tip);
    }
}

fn window_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32) / 96.0
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

/// Drops all `RefCell` borrows BEFORE invoking re-entrant Win32 APIs (`ShowWindow`,
/// `SetWindowPos`, `SetForegroundWindow`, `TrackPopupMenuEx`, `DestroyWindow`).
fn do_show_popup(cell: &RefCell<AppState>, hwnd: HWND) {
    let scale = {
        let Ok(mut app) = cell.try_borrow_mut() else {
            return;
        };
        app.refresh_system_theme();
        app.poll_shm();
        app.visible = true;
        app.set_timer_mode(true);
        window_scale(hwnd)
    };
    position_bottom_right(hwnd, scale);
    unsafe {
        SetForegroundWindow(hwnd);
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

fn do_hide_popup(cell: &RefCell<AppState>, hwnd: HWND) {
    let should_hide = {
        let Ok(mut app) = cell.try_borrow_mut() else {
            return;
        };
        if !app.visible {
            false
        } else {
            app.visible = false;
            app.about_open = false;
            app.hover = HitTarget::None;
            app.tracking_mouse = false;
            app.set_timer_mode(false);
            true
        }
    };
    if should_hide {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn do_show_about(cell: &RefCell<AppState>, hwnd: HWND) {
    if let Ok(mut app) = cell.try_borrow_mut() {
        app.about_open = true;
        app.hover = HitTarget::None;
    }
    do_show_popup(cell, hwnd);
}

fn open_website_url(hwnd: HWND) {
    let op = to_wide_null("open");
    let url = to_wide_null(WEBSITE_URL);
    unsafe {
        ShellExecuteW(
            hwnd,
            op.as_ptr(),
            url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr_state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<AppState>;
    if ptr_state.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let cell = &*ptr_state;

    // Handle TaskbarCreated outside any long borrow
    let taskbar_msg = cell
        .try_borrow()
        .ok()
        .map(|a| a.msg_taskbar_created)
        .unwrap_or(0);
    if msg == taskbar_msg && taskbar_msg != 0 {
        if let Ok(mut app) = cell.try_borrow_mut() {
            let strs = strings(app.lang);
            let kind = IconKind::from_state(app.live, app.snap.active_state, app.snap.mode);
            let tip = format!(
                "X-Fi Smart 5.1/7.1 — {}",
                strs.state_badge(app.live, app.snap.active_state, app.snap.mode)
            );
            let tb_light = app.taskbar_is_light;
            app.tray.add_or_restore(kind, tb_light, &tip);
        }
        return 0;
    }

    match msg {
        WM_TRAYICON => {
            let ev = (lp & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP => {
                    let is_vis = cell.try_borrow().ok().is_some_and(|a| a.visible);
                    if is_vis {
                        do_hide_popup(cell, hwnd);
                    } else {
                        do_show_popup(cell, hwnd);
                    }
                }
                WM_RBUTTONUP => {
                    // Snapshot menu parameters and release borrow before TrackPopupMenuEx!
                    let menu_args = cell.try_borrow().ok().map(|app| {
                        (
                            strings(app.lang),
                            app.snap.mode,
                            app.snap.stereo_upmix,
                            app.snap.unlatch_silence_ms,
                            app.snap.threshold_db_x10,
                            app.prefs.theme,
                            app.prefs.lang,
                        )
                    });
                    if let Some((strs, mode, upmix, ms, db, tpref, lpref)) = menu_args {
                        show_context_menu(hwnd, strs, mode, upmix, ms, db, tpref, lpref);
                    }
                }
                _ => {}
            }
            0
        }
        WM_APP_SHOW_POPUP => {
            do_show_popup(cell, hwnd);
            0
        }
        WM_SETTINGCHANGE => {
            if lparam_is_immersive_color_set(lp) {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    app.refresh_system_theme();
                }
            }
            0
        }
        WM_THEMECHANGED => {
            if let Ok(mut app) = cell.try_borrow_mut() {
                app.refresh_system_theme();
            }
            0
        }
        WM_DPICHANGED => {
            if lp != 0 {
                let suggested = *(lp as *const RECT);
                let is_vis = cell.try_borrow().ok().is_some_and(|a| a.visible);
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                if is_vis {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            0
        }
        WM_TIMER => {
            if wp == TIMER_POLL_ID {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    app.poll_shm();
                }
            }
            0
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            if id == IDM_SHOW_POPUP {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    app.about_open = false;
                }
                do_show_popup(cell, hwnd);
            } else if id == IDM_ABOUT {
                do_show_about(cell, hwnd);
            } else if id == IDM_EXIT {
                DestroyWindow(hwnd);
            } else if let Ok(mut app) = cell.try_borrow_mut() {
                match id {
                    IDM_MODE_AUTO => app.apply_patch(ControlPatch::Mode(ControlMode::Auto)),
                    IDM_MODE_FORCE_71 => {
                        app.apply_patch(ControlPatch::Mode(ControlMode::Force71Native))
                    }
                    IDM_MODE_FORCE_51 => {
                        app.apply_patch(ControlPatch::Mode(ControlMode::Force51ToSide))
                    }
                    IDM_MODE_BYPASS => app.apply_patch(ControlPatch::Mode(ControlMode::Bypass)),
                    IDM_UPMIX => app.toggle_upmix(),
                    IDM_UNLATCH_1500 => app.apply_patch(ControlPatch::UnlatchMs(1500)),
                    IDM_UNLATCH_2500 => app.apply_patch(ControlPatch::UnlatchMs(2500)),
                    IDM_UNLATCH_5000 => app.apply_patch(ControlPatch::UnlatchMs(5000)),
                    IDM_THRESH_60 => app.apply_patch(ControlPatch::ThresholdDbX10(-600)),
                    IDM_THRESH_72 => app.apply_patch(ControlPatch::ThresholdDbX10(-720)),
                    IDM_THRESH_84 => app.apply_patch(ControlPatch::ThresholdDbX10(-840)),
                    IDM_THEME_AUTO => app.set_theme_pref(ThemePref::Auto),
                    IDM_THEME_DARK => app.set_theme_pref(ThemePref::Dark),
                    IDM_THEME_LIGHT => app.set_theme_pref(ThemePref::Light),
                    IDM_LANG_AUTO => app.set_lang_pref(LangPref::Auto),
                    IDM_LANG_EN => app.set_lang_pref(LangPref::En),
                    IDM_LANG_VI => app.set_lang_pref(LangPref::Vi),
                    IDM_LANG_ZH => app.set_lang_pref(LangPref::Zh),
                    IDM_AUTOSTART => {
                        let enabled = autostart::is_enabled();
                        if !autostart::set_enabled(!enabled) {
                            MessageBeep(MB_ICONWARNING);
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) == (WA_INACTIVE as usize) {
                do_hide_popup(cell, hwnd);
            }
            0
        }
        WM_KEYDOWN => {
            if wp == (VK_ESCAPE as usize) {
                let closed_about = if let Ok(mut app) = cell.try_borrow_mut() {
                    if app.about_open {
                        app.about_open = false;
                        app.hover = HitTarget::None;
                        InvalidateRect(hwnd, ptr::null(), 0);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !closed_about {
                    do_hide_popup(cell, hwnd);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            let mut cr: RECT = core::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            let layout =
                PopupLayout::compute(cr.right - cr.left, cr.bottom - cr.top, window_scale(hwnd));
            let about_open = cell.try_borrow().ok().is_some_and(|a| a.about_open);
            let hit = layout.hit_test(x, y, about_open);
            let need_track = {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    let nt = !app.tracking_mouse;
                    if hit != app.hover {
                        app.hover = hit;
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                    nt
                } else {
                    false
                }
            };
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme) != 0 {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        app.tracking_mouse = true;
                    }
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Ok(mut app) = cell.try_borrow_mut() {
                app.tracking_mouse = false;
                if app.hover != HitTarget::None {
                    app.hover = HitTarget::None;
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            let mut cr: RECT = core::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            let layout =
                PopupLayout::compute(cr.right - cr.left, cr.bottom - cr.top, window_scale(hwnd));
            let about_open = cell.try_borrow().ok().is_some_and(|a| a.about_open);
            match layout.hit_test(x, y, about_open) {
                HitTarget::CloseBtn => do_hide_popup(cell, hwnd),
                HitTarget::InfoBtn => {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        app.about_open = !app.about_open;
                        app.hover = HitTarget::None;
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                }
                HitTarget::AboutBackBtn => {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        app.about_open = false;
                        app.hover = HitTarget::None;
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                }
                HitTarget::WebsiteLink => {
                    open_website_url(hwnd);
                    do_hide_popup(cell, hwnd);
                }
                HitTarget::ThemeBtn => {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        let next = match app.prefs.theme {
                            ThemePref::Auto => ThemePref::Light,
                            ThemePref::Light => ThemePref::Dark,
                            ThemePref::Dark => ThemePref::Auto,
                        };
                        app.set_theme_pref(next);
                    }
                }
                HitTarget::Mode(m) => {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        app.apply_patch(ControlPatch::Mode(m));
                    }
                }
                HitTarget::Unlatch(ms) => {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        app.apply_patch(ControlPatch::UnlatchMs(ms));
                    }
                }
                HitTarget::Upmix => {
                    if let Ok(mut app) = cell.try_borrow_mut() {
                        app.toggle_upmix();
                    }
                }
                HitTarget::None => {}
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    let scale = window_scale(hwnd);
                    let palette = UiPalette::for_dark(app.is_dark);
                    let AppState {
                        lang,
                        fonts,
                        snap,
                        live,
                        shm,
                        display_in_peak,
                        display_out_peak,
                        display_in_rms,
                        display_out_rms,
                        hover,
                        about_open,
                        ..
                    } = &mut *app;
                    paint_popup(
                        hwnd,
                        hdc,
                        scale,
                        &palette,
                        *lang,
                        fonts,
                        snap,
                        *live,
                        shm.is_some(),
                        display_in_peak,
                        display_out_peak,
                        display_in_rms,
                        display_out_rms,
                        *hover,
                        *about_open,
                    );
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_ENDSESSION => {
            // Only tear down when Windows confirms the session is actually ending (wParam == TRUE)
            if wp != 0 {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_POLL_ID);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let mutex_w = to_wide_null(MUTEX_NAME);
        let hmutex = CreateMutexW(ptr::null(), 0, mutex_w.as_ptr());
        if !hmutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let cls_w = to_wide_null(WINDOW_CLASS);
            let existing = FindWindowW(cls_w.as_ptr(), ptr::null());
            if !existing.is_null() {
                PostMessageW(existing, WM_APP_SHOW_POPUP, 0, 0);
            }
            CloseHandle(hmutex);
            return;
        }

        let hinst = GetModuleHandleW(ptr::null());
        let cls_w = to_wide_null(WINDOW_CLASS);
        let hicon = LoadImageW(
            hinst,
            IDI_APP_ICON as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        let hicon_sm = LoadImageW(
            hinst,
            IDI_APP_ICON as *const u16,
            IMAGE_ICON,
            16,
            16,
            LR_SHARED,
        );
        let mut wc: WNDCLASSEXW = core::mem::zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.hIcon = hicon;
        wc.hIconSm = hicon_sm;
        wc.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        wc.lpszClassName = cls_w.as_ptr();
        if RegisterClassExW(&wc) == 0 {
            if !hmutex.is_null() {
                CloseHandle(hmutex);
            }
            return;
        }

        let title_w = to_wide_null("X-Fi Smart 5.1/7.1");
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            cls_w.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            0,
            0,
            popup::BASE_W,
            popup::BASE_H,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );
        if hwnd.is_null() {
            if !hmutex.is_null() {
                CloseHandle(hmutex);
            }
            return;
        }

        let taskbar_msg_w = to_wide_null("TaskbarCreated");
        let msg_taskbar_created = RegisterWindowMessageW(taskbar_msg_w.as_ptr());

        let app = Box::new(RefCell::new(AppState::new(hwnd, msg_taskbar_created)));
        let app_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
        (*app_ptr).borrow().set_timer_mode(false);

        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(app_ptr));
        if !hmutex.is_null() {
            CloseHandle(hmutex);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::PathBuf;
    use xfi_shared_ipc::shm::ShmHost;

    const SAVED: PersistedConfig = PersistedConfig {
        mode: ControlMode::Auto,
        unlatch_silence_ms: 7000,
        threshold_db_x10: -840,
        stereo_upmix: true,
    };
    const TO_BYPASS: ControlPatch = ControlPatch::Mode(ControlMode::Bypass);

    fn saved_ini(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ja_xfi_tray_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.ini");
        SAVED.save_to_path(&path).unwrap();
        path
    }

    fn live_control(tag: &str, cfg: &PersistedConfig) -> ShmHost {
        let name = format!("Local\\JA_XFi_Tray_{tag}_{}", std::process::id());
        ShmHost::create_named_for_test(&name, cfg).unwrap()
    }

    /// Lets others read the file but not replace it, like a backup or editor.
    fn block_saving(path: &Path) -> fs::File {
        const FILE_SHARE_READ: u32 = 1;
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .unwrap()
    }

    #[test]
    fn a_failed_save_leaves_audio_on_the_saved_setting() {
        let path = saved_ini("locked");
        let host = live_control("locked", &SAVED);
        let before = host.state().load_control_raw();

        let holder = block_saving(&path);
        assert!(save_and_apply_patch(&path, Some(host.state()), TO_BYPASS).is_err());
        assert_eq!(host.state().load_control_raw(), before);
        drop(holder);

        let wanted = PersistedConfig {
            mode: ControlMode::Bypass,
            ..SAVED
        };
        let saved = save_and_apply_patch(&path, Some(host.state()), TO_BYPASS).unwrap();
        assert_eq!(saved, wanted);
        assert_eq!(control_to_config(host.state().load_control()), wanted);
        assert_eq!(PersistedConfig::load_from_path(&path).unwrap(), wanted);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn each_patch_changes_one_field_of_the_live_control() {
        let path = saved_ini("fields");
        let live = PersistedConfig {
            mode: ControlMode::Force51ToSide,
            ..SAVED
        };
        let host = live_control("fields", &live);
        for (patch, wanted) in [
            (
                ControlPatch::UnlatchMs(1500),
                PersistedConfig {
                    unlatch_silence_ms: 1500,
                    ..live
                },
            ),
            (
                ControlPatch::StereoUpmix(false),
                PersistedConfig {
                    unlatch_silence_ms: 1500,
                    stereo_upmix: false,
                    ..live
                },
            ),
            (
                ControlPatch::StereoUpmix(true),
                PersistedConfig {
                    unlatch_silence_ms: 1500,
                    ..live
                },
            ),
            (
                ControlPatch::ThresholdDbX10(-600),
                PersistedConfig {
                    unlatch_silence_ms: 1500,
                    threshold_db_x10: -600,
                    ..live
                },
            ),
        ] {
            save_and_apply_patch(&path, Some(host.state()), patch).unwrap();
            assert_eq!(control_to_config(host.state().load_control()), wanted);
            assert_eq!(PersistedConfig::load_from_path(&path).unwrap(), wanted);
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_change_goes_to_the_global_mapping_as_soon_as_it_exists() {
        let path = saved_ini("upgrade");
        let local = live_control("upgrade_local", &SAVED);
        let global = live_control("upgrade_global", &SAVED);
        let open = |tag: &str| {
            let name = format!("Local\\JA_XFi_Tray_{tag}_{}", std::process::id());
            ShmClient::open_named_for_test(&name)
        };
        let client = open("upgrade_local").unwrap();
        assert!(better_mapping(Some(&client), || None).is_none());

        let upgraded = better_mapping(Some(&client), || open("upgrade_global")).unwrap();
        save_and_apply_patch(&path, Some(upgraded.state()), TO_BYPASS).unwrap();
        assert_eq!(global.state().load_control().mode, ControlMode::Bypass);
        assert_eq!(local.state().load_control().mode, SAVED.mode);
        assert!(better_mapping(None, || open("upgrade_global")).is_some());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_change_is_shown_even_if_the_plugin_died_inside_a_block() {
        let host = live_control("died_in_block", &SAVED);
        host.state().begin_telemetry_block().finish();
        assert!(is_worth_showing(&host.state().read_snapshot(), true));

        let _ = host.state().begin_telemetry_block();
        host.state().apply_control(ControlMode::Bypass, 2500, -720);
        let snap = host.state().read_snapshot();
        assert!(!is_worth_showing(&snap, true));
        assert!(is_worth_showing(&snap, false));
        assert_eq!(snap.mode, ControlMode::Bypass);
    }

    #[test]
    fn without_the_plugin_an_unreadable_file_is_not_replaced() {
        let path = saved_ini("unreadable");
        let damaged = b"m\0o\0d\0e\0=\x003\0";
        fs::write(&path, damaged).unwrap();
        assert!(save_and_apply_patch(&path, None, TO_BYPASS).is_err());
        assert_eq!(fs::read(&path).unwrap(), damaged);

        fs::remove_file(&path).unwrap();
        let created = save_and_apply_patch(&path, None, TO_BYPASS).unwrap();
        assert_eq!(
            created,
            PersistedConfig {
                mode: ControlMode::Bypass,
                ..PersistedConfig::default()
            }
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
