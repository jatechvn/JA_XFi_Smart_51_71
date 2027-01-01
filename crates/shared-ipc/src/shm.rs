use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::Ordering;

use crate::config::PersistedConfig;
use crate::{SharedState, SHM_NAME_GLOBAL, SHM_NAME_LOCAL};

type Handle = *mut c_void;
const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;

const PAGE_READWRITE: u32 = 0x04;
const FILE_MAP_WRITE: u32 = 0x0002;
const FILE_MAP_READ: u32 = 0x0004;
const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
const ERROR_ACCESS_DENIED: u32 = 5;
const SDDL_REVISION_1: u32 = 1;

// SYSTEM, LOCAL SERVICE (audiodg.exe), Administrators: Full Access
// Authenticated Users: Read + Write
// Mandatory Label: Medium IL so non-elevated Tray App can write Control fields.
const SHM_SDDL_WITH_ML: &str = "D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;GRGW;;;AU)S:(ML;;NW;;;ME)";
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
        let handle = CreateFileMappingW(INVALID_HANDLE_VALUE, sa_ptr, PAGE_READWRITE, 0, size, name_w.as_ptr());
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

pub struct ShmHost {
    handle: Handle,
    view: *mut SharedState,
    is_global: bool,
}

unsafe impl Send for ShmHost {}
unsafe impl Sync for ShmHost {}

impl ShmHost {
    pub fn create_or_open(cfg: &PersistedConfig) -> Option<Self> {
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

            Self::finish_open(handle, cfg, is_global)
        }
    }

    pub fn create_named_for_test(name: &str, cfg: &PersistedConfig) -> Option<Self> {
        unsafe {
            let (handle, _) = create_mapping_with_sd(name, false);
            Self::finish_open(handle, cfg, false)
        }
    }

    unsafe fn finish_open(handle: Handle, cfg: &PersistedConfig, is_global: bool) -> Option<Self> {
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
        let state = &*view;
        state.init_if_needed(cfg, GetCurrentProcessId());
        state.header.active_instances.fetch_add(1, Ordering::Relaxed);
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

impl Drop for ShmHost {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() {
                (*self.view)
                    .header
                    .active_instances
                    .fetch_sub(1, Ordering::Relaxed);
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
            let mut handle = open_mapping(SHM_NAME_GLOBAL, FILE_MAP_READ | FILE_MAP_WRITE);
            let mut is_global = !handle.is_null();

            if handle.is_null() {
                handle = open_mapping(SHM_NAME_LOCAL, FILE_MAP_READ | FILE_MAP_WRITE);
                is_global = false;
            }

            Self::finish_open(handle, is_global)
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
