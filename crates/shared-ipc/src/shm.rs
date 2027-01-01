use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::Ordering;

use crate::config::PersistedConfig;
use crate::{
    OwnerRole, SharedState, ENV_SHM_DISABLE, ENV_SHM_NAME, SHM_NAME_GLOBAL, SHM_NAME_LOCAL,
};

type Handle = *mut c_void;
const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;

const PAGE_READWRITE: u32 = 0x04;
const FILE_MAP_WRITE: u32 = 0x0002;
const FILE_MAP_READ: u32 = 0x0004;
const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
const ERROR_ACCESS_DENIED: u32 = 5;
const SDDL_REVISION_1: u32 = 1;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const STILL_ACTIVE: u32 = 259;

/// Audio an instance must process while the owner's heartbeat stands still
/// before it takes telemetry over. Stays below the Tray's 600 ms stale limit,
/// so the display does not drop to standby during a hand-over.
const TELEMETRY_STALL_SECS: f32 = 0.25;

// SYSTEM, LOCAL SERVICE (audiodg.exe), Administrators: Full Access
// Authenticated Users: Read + Write
// Mandatory Label: Medium IL so non-elevated Tray App can write Control fields.
const SHM_SDDL_WITH_ML: &str =
    "D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;GRGW;;;AU)S:(ML;;NW;;;ME)";
const SHM_SDDL_DACL_ONLY: &str = "D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;GRGW;;;AU)";

#[repr(C)]
struct SecurityAttributes {
    n_length: u32,
    lp_security_descriptor: *mut c_void,
    b_inherit_handle: i32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(
        h_file: Handle,
        lp_file_mapping_attributes: *const SecurityAttributes,
        fl_protect: u32,
        dw_maximum_size_high: u32,
        dw_maximum_size_low: u32,
        lp_name: *const u16,
    ) -> Handle;

    fn OpenFileMappingW(
        dw_desired_access: u32,
        b_inherit_handle: i32,
        lp_name: *const u16,
    ) -> Handle;

    fn MapViewOfFile(
        h_file_mapping_object: Handle,
        dw_desired_access: u32,
        dw_file_offset_high: u32,
        dw_file_offset_low: u32,
        dw_number_of_bytes_to_map: usize,
    ) -> *mut c_void;

    fn UnmapViewOfFile(lp_base_address: *const c_void) -> i32;
    fn CloseHandle(h_object: Handle) -> i32;
    fn GetLastError() -> u32;
    fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    fn GetCurrentProcessId() -> u32;
    fn ProcessIdToSessionId(dw_process_id: u32, p_session_id: *mut u32) -> i32;
    fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> Handle;
    fn GetExitCodeProcess(h_process: Handle, lp_exit_code: *mut u32) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        string_security_descriptor: *const u16,
        string_sd_revision: u32,
        security_descriptor: *mut *mut c_void,
        security_descriptor_size: *mut u32,
    ) -> i32;
}

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

unsafe fn create_sd(sddl: &str) -> *mut c_void {
    let sddl_w = to_wide_null(sddl);
    let mut sd: *mut c_void = ptr::null_mut();
    let mut sd_size: u32 = 0;
    let ok = ConvertStringSecurityDescriptorToSecurityDescriptorW(
        sddl_w.as_ptr(),
        SDDL_REVISION_1,
        &mut sd,
        &mut sd_size,
    );
    if ok != 0 && !sd.is_null() {
        sd
    } else {
        ptr::null_mut()
    }
}

unsafe fn create_mapping_with_sd(name: &str, use_sddl: bool) -> (Handle, u32) {
    let name_w = to_wide_null(name);
    let size = size_of::<SharedState>() as u32;

    if use_sddl {
        let mut sd = create_sd(SHM_SDDL_WITH_ML);
        if sd.is_null() {
            sd = create_sd(SHM_SDDL_DACL_ONLY);
        }
        let sa = SecurityAttributes {
            n_length: size_of::<SecurityAttributes>() as u32,
            lp_security_descriptor: sd,
            b_inherit_handle: 0,
        };
        let sa_ptr = if sd.is_null() {
            ptr::null()
        } else {
            &sa as *const SecurityAttributes
        };
        let handle = CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            sa_ptr,
            PAGE_READWRITE,
            0,
            size,
            name_w.as_ptr(),
        );
        let err = if handle.is_null() { GetLastError() } else { 0 };
        if !sd.is_null() {
            LocalFree(sd);
        }
        (handle, err)
    } else {
        let handle = CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            ptr::null(),
            PAGE_READWRITE,
            0,
            size,
            name_w.as_ptr(),
        );
        let err = if handle.is_null() { GetLastError() } else { 0 };
        (handle, err)
    }
}

unsafe fn open_mapping(name: &str, access: u32) -> Handle {
    let name_w = to_wide_null(name);
    OpenFileMappingW(access, 0, name_w.as_ptr())
}

fn detect_current_role() -> OwnerRole {
    let pid = unsafe { GetCurrentProcessId() };
    let mut session_id: u32 = 1;
    let in_session_0 =
        unsafe { ProcessIdToSessionId(pid, &mut session_id) != 0 && session_id == 0 };
    let is_audiodg = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().eq_ignore_ascii_case("audiodg.exe"))
        })
        .unwrap_or(false);
    if is_audiodg || in_session_0 {
        OwnerRole::AudioService
    } else {
        OwnerRole::TestHost
    }
}

/// Checks if a PID is still alive. Returns `false` if the process has exited.
/// If access is denied (`ERROR_ACCESS_DENIED`), assume it IS alive (e.g. protected `audiodg.exe`).
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut exit_code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut exit_code);
        CloseHandle(h);
        ok != 0 && exit_code == STILL_ACTIVE
    }
}

/// Takes a free slot, or one left behind by a process that was killed.
fn claim_instance_slot(state: &SharedState, pid: u32) -> Option<usize> {
    state.header.instance_pids.iter().position(|slot| {
        let owner = slot.load(Ordering::Relaxed);
        !is_pid_alive(owner)
            && slot
                .compare_exchange(owner, pid, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
    })
}

pub struct ShmHost {
    handle: Handle,
    view: *mut SharedState,
    is_global: bool,
    publisher_token: u64,
    /// Index into `instance_pids`, `None` if the table was full.
    instance_slot: Option<usize>,
    /// Last `(publisher, heartbeat)` pair seen while another instance owned telemetry.
    watched_beat: (u64, u64),
    stalled_secs: f32,
}

unsafe impl Send for ShmHost {}
unsafe impl Sync for ShmHost {}

impl ShmHost {
    pub fn create_or_open(cfg: &PersistedConfig) -> Option<Self> {
        if let Ok(dis) = std::env::var(ENV_SHM_DISABLE) {
            if matches!(
                dis.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            ) {
                return None;
            }
        }
        if let Ok(custom_name) = std::env::var(ENV_SHM_NAME) {
            let trimmed = custom_name.trim();
            if !trimmed.is_empty() {
                let is_global = trimmed.starts_with("Global\\");
                unsafe {
                    let (handle, _) = create_mapping_with_sd(trimmed, is_global);
                    return Self::finish_open(handle, cfg, is_global, OwnerRole::TestHost);
                }
            }
        }

        let role = detect_current_role();
        // Desktop hosts and Benchmark use a session-local mapping by default.
        // The production Global mapping only has audio-service publishers.
        if role == OwnerRole::TestHost {
            unsafe {
                let (handle, _) = create_mapping_with_sd(SHM_NAME_LOCAL, false);
                return Self::finish_open(handle, cfg, false, role);
            }
        }
        unsafe {
            let (mut handle, err) = create_mapping_with_sd(SHM_NAME_GLOBAL, true);
            let mut is_global = !handle.is_null();

            if handle.is_null() && err == ERROR_ACCESS_DENIED {
                handle = open_mapping(SHM_NAME_GLOBAL, FILE_MAP_ALL_ACCESS);
                if handle.is_null() {
                    handle = open_mapping(SHM_NAME_GLOBAL, FILE_MAP_READ | FILE_MAP_WRITE);
                }
                is_global = !handle.is_null();
            }

            if handle.is_null() {
                let (local_handle, _) = create_mapping_with_sd(SHM_NAME_LOCAL, false);
                handle = local_handle;
                is_global = false;
            }

            Self::finish_open(handle, cfg, is_global, role)
        }
    }

    pub fn create_named_for_test(name: &str, cfg: &PersistedConfig) -> Option<Self> {
        unsafe {
            let (handle, _) = create_mapping_with_sd(name, false);
            Self::finish_open(handle, cfg, false, OwnerRole::TestHost)
        }
    }

    unsafe fn finish_open(
        handle: Handle,
        cfg: &PersistedConfig,
        is_global: bool,
        role: OwnerRole,
    ) -> Option<Self> {
        if handle.is_null() {
            return None;
        }
        let view = MapViewOfFile(
            handle,
            FILE_MAP_READ | FILE_MAP_WRITE,
            0,
            0,
            size_of::<SharedState>(),
        ) as *mut SharedState;
        if view.is_null() {
            CloseHandle(handle);
            return None;
        }
        let my_pid = GetCurrentProcessId();
        let state = &*view;
        if state.init_if_needed(cfg).is_none() {
            UnmapViewOfFile(view as *const c_void);
            CloseHandle(handle);
            return None;
        }

        let tag = state.header.next_instance.fetch_add(1, Ordering::Relaxed) & 0x3fff_ffff;
        let publisher_token = (u64::from(my_pid) << 32) | ((role as u64) << 30) | u64::from(tag);
        let publisher = &state.header.publisher;
        let previous = publisher.load(Ordering::Acquire);
        if previous == 0 || !is_pid_alive((previous >> 32) as u32) {
            let _ = publisher.compare_exchange(
                previous,
                publisher_token,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }

        Some(Self {
            handle,
            view,
            is_global,
            publisher_token,
            instance_slot: claim_instance_slot(state, my_pid),
            watched_beat: (0, 0),
            stalled_secs: 0.0,
        })
    }

    /// Call once per audio block. Also takes over from an owner that stopped
    /// beating: a killed process never clears its token, and its PID can be
    /// reused, so a liveness check alone would leave telemetry dead. Progress is
    /// measured in processed audio to keep the callback free of system calls.
    #[inline]
    pub fn claim_telemetry(&mut self, block_secs: f32) -> bool {
        if self.can_publish_telemetry() {
            self.stalled_secs = 0.0;
            return true;
        }
        let state = self.state();
        let publisher = state.header.publisher.load(Ordering::Acquire);
        let beat = (publisher, state.state.heartbeat.load(Ordering::Acquire));
        // A new owner counts as progress, so two waiting instances cannot
        // steal from each other before the winner publishes its first block.
        if beat != self.watched_beat {
            self.watched_beat = beat;
            self.stalled_secs = 0.0;
            return false;
        }
        self.stalled_secs += block_secs;
        if self.stalled_secs < TELEMETRY_STALL_SECS {
            return false;
        }
        self.stalled_secs = 0.0;
        self.state()
            .header
            .publisher
            .compare_exchange(
                publisher,
                self.publisher_token,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    /// Only the owner writes telemetry. A surviving instance can claim it on
    /// the next block after a clean close, with one bounded atomic operation.
    #[inline]
    pub fn can_publish_telemetry(&self) -> bool {
        let publisher = &self.state().header.publisher;
        let current = publisher.load(Ordering::Acquire);
        current == self.publisher_token
            || (current == 0
                && publisher
                    .compare_exchange(0, self.publisher_token, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok())
    }

    #[inline]
    pub fn state(&self) -> &SharedState {
        unsafe { &*self.view }
    }

    #[inline]
    pub fn is_global(&self) -> bool {
        self.is_global
    }
}

impl Drop for ShmHost {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() {
                let st = &*self.view;
                let _ = st.header.publisher.compare_exchange(
                    self.publisher_token,
                    0,
                    Ordering::Release,
                    Ordering::Relaxed,
                );
                if let Some(slot) = self.instance_slot {
                    st.header.instance_pids[slot].store(0, Ordering::Relaxed);
                }
                UnmapViewOfFile(self.view as *const c_void);
                self.view = ptr::null_mut();
            }
            if !self.handle.is_null() {
                CloseHandle(self.handle);
                self.handle = ptr::null_mut();
            }
        }
    }
}

pub struct ShmClient {
    handle: Handle,
    view: *mut SharedState,
    is_global: bool,
}

unsafe impl Send for ShmClient {}
unsafe impl Sync for ShmClient {}

impl ShmClient {
    pub fn try_open_global() -> Option<Self> {
        unsafe {
            let handle = open_mapping(SHM_NAME_GLOBAL, FILE_MAP_READ | FILE_MAP_WRITE);
            Self::finish_open(handle, true)
        }
    }

    pub fn try_open() -> Option<Self> {
        unsafe {
            let handle = open_mapping(SHM_NAME_GLOBAL, FILE_MAP_READ | FILE_MAP_WRITE);
            Self::finish_open(handle, true).or_else(|| {
                let local = open_mapping(SHM_NAME_LOCAL, FILE_MAP_READ | FILE_MAP_WRITE);
                Self::finish_open(local, false)
            })
        }
    }

    pub fn open_named_for_test(name: &str) -> Option<Self> {
        unsafe {
            let handle = open_mapping(name, FILE_MAP_READ | FILE_MAP_WRITE);
            Self::finish_open(handle, false)
        }
    }

    unsafe fn finish_open(handle: Handle, is_global: bool) -> Option<Self> {
        if handle.is_null() {
            return None;
        }
        let view = MapViewOfFile(
            handle,
            FILE_MAP_READ | FILE_MAP_WRITE,
            0,
            0,
            size_of::<SharedState>(),
        ) as *mut SharedState;
        if view.is_null() {
            CloseHandle(handle);
            return None;
        }
        if !(*view).is_valid() {
            UnmapViewOfFile(view as *const c_void);
            CloseHandle(handle);
            return None;
        }
        Some(Self {
            handle,
            view,
            is_global,
        })
    }

    #[inline]
    pub fn state(&self) -> &SharedState {
        unsafe { &*self.view }
    }

    #[inline]
    pub fn is_global(&self) -> bool {
        self.is_global
    }
}

impl Drop for ShmClient {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() {
                UnmapViewOfFile(self.view as *const c_void);
                self.view = ptr::null_mut();
            }
            if !self.handle.is_null() {
                CloseHandle(self.handle);
                self.handle = ptr::null_mut();
            }
        }
    }
}
