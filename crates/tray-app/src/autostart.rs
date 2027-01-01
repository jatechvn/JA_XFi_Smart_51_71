use core::ptr;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "JA_XFi_Smart_51_71";

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub fn current_exe_command() -> Option<String> {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 || (len as usize) >= buf.len() {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    Some(format!("\"{}\"", path))
}

pub fn is_enabled() -> bool {
    let subkey = to_wide_null(RUN_SUBKEY);
    let val_name = to_wide_null(VALUE_NAME);
    let mut hkey: HKEY = ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut typ: u32 = 0;
        let mut cb: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            ptr::null(),
            &mut typ,
            ptr::null_mut(),
            &mut cb,
        );
        RegCloseKey(hkey);
        status == 0 && typ == REG_SZ && cb > 2
    }
}

pub fn set_enabled(enable: bool) -> bool {
    let subkey = to_wide_null(RUN_SUBKEY);
    let val_name = to_wide_null(VALUE_NAME);
    let mut hkey: HKEY = ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return false;
        }
        let ok = if enable {
            if let Some(cmd) = current_exe_command() {
                let data = to_wide_null(&cmd);
                let byte_len = (data.len() * 2) as u32;
                RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr() as *const u8,
                    byte_len,
                ) == 0
            } else {
                false
            }
        } else {
            let status = RegDeleteValueW(hkey, val_name.as_ptr());
            status == 0 || status == 2 // ERROR_FILE_NOT_FOUND
        };
        RegCloseKey(hkey);
        ok
    }
}
