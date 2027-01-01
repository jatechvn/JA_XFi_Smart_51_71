#![windows_subsystem = "windows"]

mod autostart;
mod meter;
mod popup;
mod tray;

use core::mem::size_of;
use core::ptr;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetWindowLongPtrW,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, GWLP_USERDATA, IDC_ARROW, MSG, SW_HIDE, WM_ACTIVATE, WM_APP,
    WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_TIMER, WA_INACTIVE, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const core::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut core::ffi::c_void;
}
use xfi_shared_ipc::config::PersistedConfig;
use xfi_shared_ipc::shm::ShmClient;
use xfi_shared_ipc::{ControlMode, TelemetrySnapshot, NUM_CHANNELS};

use popup::{apply_win11_style, paint_popup, position_bottom_right, HitTarget, PopupLayout, UiFonts};
use tray::{
    show_context_menu, IconKind, TrayIcon, IDM_AUTOSTART, IDM_EXIT, IDM_MODE_AUTO, IDM_MODE_BYPASS,
    IDM_MODE_FORCE_51, IDM_MODE_FORCE_71, IDM_SHOW_POPUP, IDM_THRESH_60, IDM_THRESH_72,
    IDM_THRESH_84, IDM_UNLATCH_1500, IDM_UNLATCH_2500, IDM_UNLATCH_5000, WM_TRAYICON,
};

const WINDOW_CLASS: &str = "JA_XFi_Smart_51_71_Popup";
const MUTEX_NAME: &str = "Local\\JA_XFi_Smart_51_71_Tray_Mutex";
const WM_APP_SHOW_POPUP: u32 = WM_APP + 2;

const TIMER_POLL_ID: usize = 1;
const POLL_FAST_MS: u32 = 33;  // ~30 FPS when popup is visible
const POLL_SLOW_MS: u32 = 300; // ~0.0% CPU when hidden
const HEARTBEAT_STALE_MS: u64 = 600;
const RECONNECT_MS: u64 = 1000;

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

struct AppState {
    hwnd: HWND,
    tray: TrayIcon,
    fonts: UiFonts,
    shm: Option<ShmClient>,
    cfg: PersistedConfig,
    snap: TelemetrySnapshot,
    live: bool,
    visible: bool,
    hover: HitTarget,
    last_heartbeat: u64,
    last_heartbeat_at: Instant,
    last_reconnect_at: Instant,
    display_in_peak: [f32; NUM_CHANNELS],
    display_out_peak: [f32; NUM_CHANNELS],
    display_in_rms: [f32; NUM_CHANNELS],
    display_out_rms: [f32; NUM_CHANNELS],
    msg_taskbar_created: u32,
}

impl AppState {
    fn new(hwnd: HWND, msg_taskbar_created: u32) -> Self {
        let cfg = PersistedConfig::load_default();
        let shm = ShmClient::try_open();
        let mut snap = TelemetrySnapshot {
            mode: cfg.mode,
            unlatch_silence_ms: cfg.unlatch_silence_ms,
            threshold_db_x10: cfg.threshold_db_x10,
            ..Default::default()
        };
        if let Some(c) = shm.as_ref() {
            snap = c.state().read_snapshot();
        }
        let scale = window_scale(hwnd);
        let mut s = Self {
            hwnd,
            tray: TrayIcon::new(hwnd),
            fonts: UiFonts::new(scale),
            shm,
            cfg,
            snap,
            live: false,
            visible: false,
            hover: HitTarget::None,
            last_heartbeat: 0,
            last_heartbeat_at: Instant::now() - Duration::from_secs(5),
            last_reconnect_at: Instant::now() - Duration::from_secs(5),
            display_in_peak: [0.0; NUM_CHANNELS],
            display_out_peak: [0.0; NUM_CHANNELS],
            display_in_rms: [0.0; NUM_CHANNELS],
            display_out_rms: [0.0; NUM_CHANNELS],
            msg_taskbar_created,
        };
        s.update_tray();
        s
    }

    fn set_timer_mode(&self, fast: bool) {
        let interval = if fast { POLL_FAST_MS } else { POLL_SLOW_MS };
        unsafe {
            SetTimer(self.hwnd, TIMER_POLL_ID, interval, None);
        }
    }

    fn show_popup(&mut self) {
        let scale = window_scale(self.hwnd);
        self.poll_shm();
        position_bottom_right(self.hwnd, scale);
        self.visible = true;
        self.set_timer_mode(true);
        unsafe {
            SetForegroundWindow(self.hwnd);
            InvalidateRect(self.hwnd, ptr::null(), 0);
        }
    }

    fn hide_popup(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.hover = HitTarget::None;
        self.set_timer_mode(false);
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn apply_setting(&mut self, mode: ControlMode, unlatch_ms: u32, thresh_db_x10: i32) {
        self.cfg.mode = mode;
        self.cfg.unlatch_silence_ms = unlatch_ms;
        self.cfg.threshold_db_x10 = thresh_db_x10;
        let _ = self.cfg.save_default();

        if self.shm.is_none() {
            self.shm = ShmClient::try_open();
        }
        if let Some(c) = self.shm.as_ref() {
            c.state().apply_control(mode, unlatch_ms, thresh_db_x10);
            self.snap = c.state().read_snapshot();
        } else {
            self.snap.mode = mode;
            self.snap.unlatch_silence_ms = unlatch_ms;
            self.snap.threshold_db_x10 = thresh_db_x10;
        }
        self.update_tray();
        if self.visible {
            unsafe { InvalidateRect(self.hwnd, ptr::null(), 0); }
        }
    }

    fn poll_shm(&mut self) {
        let now = Instant::now();
        if self.shm.is_none() {
            if now.duration_since(self.last_reconnect_at) >= Duration::from_millis(RECONNECT_MS) {
                self.last_reconnect_at = now;
                self.shm = ShmClient::try_open();
                if let Some(c) = self.shm.as_ref() {
                    // Sync tray persisted choice if user changed it before audiodg started
                    c.state().apply_control(
                        self.cfg.mode,
                        self.cfg.unlatch_silence_ms,
                        self.cfg.threshold_db_x10,
                    );
                }
            }
        }

        if let Some(c) = self.shm.as_ref() {
            let snap = c.state().read_snapshot();
            if snap.heartbeat != self.last_heartbeat {
                self.last_heartbeat = snap.heartbeat;
                self.last_heartbeat_at = now;
                self.live = true;
            } else if now.duration_since(self.last_heartbeat_at) > Duration::from_millis(HEARTBEAT_STALE_MS) {
                self.live = false;
            }
            self.snap = snap;
        } else {
            self.live = false;
            self.snap.mode = self.cfg.mode;
            self.snap.unlatch_silence_ms = self.cfg.unlatch_silence_ms;
            self.snap.threshold_db_x10 = self.cfg.threshold_db_x10;
        }

        // Smooth decay to zero when audio stops so meters settle cleanly
        let decay = if self.visible { 0.80 } else { 0.50 };
        for ch in 0..NUM_CHANNELS {
            if self.live {
                self.display_in_peak[ch] = self.snap.in_peak[ch];
                self.display_out_peak[ch] = self.snap.out_peak[ch];
                self.display_in_rms[ch] = self.snap.in_rms[ch];
                self.display_out_rms[ch] = self.snap.out_rms[ch];
            } else {
                self.display_in_peak[ch] *= decay;
                self.display_out_peak[ch] *= decay;
                self.display_in_rms[ch] *= decay;
                self.display_out_rms[ch] *= decay;
                if self.display_in_peak[ch] < 1.0e-5 { self.display_in_peak[ch] = 0.0; }
                if self.display_out_peak[ch] < 1.0e-5 { self.display_out_peak[ch] = 0.0; }
                if self.display_in_rms[ch] < 1.0e-5 { self.display_in_rms[ch] = 0.0; }
                if self.display_out_rms[ch] < 1.0e-5 { self.display_out_rms[ch] = 0.0; }
            }
        }

        self.update_tray();
        if self.visible {
            unsafe { InvalidateRect(self.hwnd, ptr::null(), 0); }
        }
    }

    fn update_tray(&mut self) {
        let kind = IconKind::from_state(self.live, self.snap.active_state, self.snap.mode);
        let tip = if self.shm.is_none() {
            format!("X-Fi Smart 5.1/7.1 — {} (Chờ Audio)", self.snap.mode.short_label())
        } else if !self.live {
            format!("X-Fi Smart 5.1/7.1 — {} (Standby)", self.snap.mode.short_label())
        } else {
            format!(
                "X-Fi Smart 5.1/7.1 — {} ({:.0} kHz)",
                self.snap.active_state.label(),
                (self.snap.sample_rate_hz as f32) / 1000.0
            )
        };
        self.tray.update(kind, &tip);
    }

    fn handle_command(&mut self, id: usize) {
        match id {
            IDM_MODE_AUTO => self.apply_setting(ControlMode::Auto, self.cfg.unlatch_silence_ms, self.cfg.threshold_db_x10),
            IDM_MODE_FORCE_71 => self.apply_setting(ControlMode::Force71Native, self.cfg.unlatch_silence_ms, self.cfg.threshold_db_x10),
            IDM_MODE_FORCE_51 => self.apply_setting(ControlMode::Force51ToSide, self.cfg.unlatch_silence_ms, self.cfg.threshold_db_x10),
            IDM_MODE_BYPASS => self.apply_setting(ControlMode::Bypass, self.cfg.unlatch_silence_ms, self.cfg.threshold_db_x10),
            IDM_UNLATCH_1500 => self.apply_setting(self.cfg.mode, 1500, self.cfg.threshold_db_x10),
            IDM_UNLATCH_2500 => self.apply_setting(self.cfg.mode, 2500, self.cfg.threshold_db_x10),
            IDM_UNLATCH_5000 => self.apply_setting(self.cfg.mode, 5000, self.cfg.threshold_db_x10),
            IDM_THRESH_60 => self.apply_setting(self.cfg.mode, self.cfg.unlatch_silence_ms, -600),
            IDM_THRESH_72 => self.apply_setting(self.cfg.mode, self.cfg.unlatch_silence_ms, -720),
            IDM_THRESH_84 => self.apply_setting(self.cfg.mode, self.cfg.unlatch_silence_ms, -840),
            IDM_SHOW_POPUP => self.show_popup(),
            IDM_AUTOSTART => {
                let enabled = autostart::is_enabled();
                let _ = autostart::set_enabled(!enabled);
            }
            IDM_EXIT => unsafe { PostMessageW(self.hwnd, WM_DESTROY, 0, 0); },
            _ => {}
        }
    }
}

fn window_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { (dpi as f32) / 96.0 }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let x = (lp & 0xFFFF) as i16 as i32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr_state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr_state.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &mut *ptr_state;

    if msg == app.msg_taskbar_created && app.msg_taskbar_created != 0 {
        let kind = IconKind::from_state(app.live, app.snap.active_state, app.snap.mode);
        let tip = format!("X-Fi Smart 5.1/7.1 — {}", app.snap.active_state.label());
        app.tray.add_or_restore(kind, &tip);
        return 0;
    }

    match msg {
        WM_TRAYICON => {
            let ev = (lp & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP => {
                    if app.visible { app.hide_popup(); } else { app.show_popup(); }
                }
                WM_RBUTTONUP => {
                    show_context_menu(
                        hwnd,
                        app.snap.mode,
                        app.snap.unlatch_silence_ms,
                        app.snap.threshold_db_x10,
                    );
                }
                _ => {}
            }
            0
        }
        WM_APP_SHOW_POPUP => {
            app.show_popup();
            0
        }
        WM_TIMER => {
            if wp == TIMER_POLL_ID {
                app.poll_shm();
            }
            0
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            app.handle_command(id);
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) == (WA_INACTIVE as usize) {
                app.hide_popup();
            }
            0
        }
        WM_KEYDOWN => {
            if wp == (VK_ESCAPE as usize) {
                app.hide_popup();
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            let mut cr: windows_sys::Win32::Foundation::RECT = core::mem::zeroed();
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut cr);
            let layout = PopupLayout::compute(cr.right - cr.left, cr.bottom - cr.top, window_scale(hwnd));
            let hit = layout.hit_test(x, y);
            if hit != app.hover {
                app.hover = hit;
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            let mut cr: windows_sys::Win32::Foundation::RECT = core::mem::zeroed();
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut cr);
            let layout = PopupLayout::compute(cr.right - cr.left, cr.bottom - cr.top, window_scale(hwnd));
            match layout.hit_test(x, y) {
                HitTarget::CloseBtn => app.hide_popup(),
                HitTarget::Mode(m) => {
                    app.apply_setting(m, app.cfg.unlatch_silence_ms, app.cfg.threshold_db_x10);
                }
                HitTarget::Unlatch(ms) => {
                    app.apply_setting(app.cfg.mode, ms, app.cfg.threshold_db_x10);
                }
                HitTarget::None => {}
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                let scale = window_scale(hwnd);
                paint_popup(
                    hwnd,
                    hdc,
                    scale,
                    &mut app.fonts,
                    &app.snap,
                    app.live,
                    app.shm.is_some(),
                    &app.display_in_peak,
                    &app.display_out_peak,
                    &app.display_in_rms,
                    &app.display_out_rms,
                    app.hover,
                );
            }
            EndPaint(hwnd, &ps);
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
            return;
        }

        let hinst = GetModuleHandleW(ptr::null());
        let cls_w = to_wide_null(WINDOW_CLASS);
        let mut wc: WNDCLASSEXW = core::mem::zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        wc.lpszClassName = cls_w.as_ptr();
        if RegisterClassExW(&wc) == 0 {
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
            return;
        }

        apply_win11_style(hwnd);

        let taskbar_msg_w = to_wide_null("TaskbarCreated");
        let msg_taskbar_created = RegisterWindowMessageW(taskbar_msg_w.as_ptr());

        let app = Box::new(AppState::new(hwnd, msg_taskbar_created));
        let app_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
        (*app_ptr).set_timer_mode(false);

        let mut msg: MSG = core::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(app_ptr));
    }
}
