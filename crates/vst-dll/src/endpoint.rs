//! Finds the speakers whose Windows audio effects include CMSS-3D and serves their stored
//! settings to it.

use core::ffi::c_void;
use core::ptr;

use crate::com::{
    check, copy_to_task_memory, take_task_string, ComPtr, Guid, HResult, Served, ServedInterface,
    UnknownVtbl, E_INVALIDARG, E_NOTIMPL, E_POINTER, S_OK,
};

const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IID_MM_DEVICE_ENUMERATOR: Guid = Guid::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const IID_MM_DEVICE_COLLECTION: Guid = Guid::from_u128(0x0BD7A1BE_7A1A_44DB_8397_CC5392387B5E);
const IID_PROPERTY_STORE: Guid = Guid::from_u128(0x886D8EEB_8CF2_4446_8D02_CDBA1DBDCF99);

const RENDER: i32 = 0;
const DEVICE_STATE_ACTIVE: u32 = 1;

const RENDER_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";
/// Equalizer APO takes the place of the original effects and keeps their names here.
const CHILD_APO_KEY: &str = r"SOFTWARE\EqualizerAPO\Child APOs";
const FORM_FACTOR: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},0";
const FORM_FACTOR_SPEAKERS: u32 = 1;

/// HRESULT_FROM_WIN32(ERROR_NOT_FOUND)
pub const E_NO_ENDPOINT: HResult = 0x8007_0490_u32 as i32;

#[repr(C)]
struct EnumeratorVtbl {
    base: UnknownVtbl,
    enum_endpoints: unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> HResult,
}

#[repr(C)]
pub struct CollectionVtbl {
    base: UnknownVtbl,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
    item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HResult,
}

#[repr(C)]
pub struct DeviceVtbl {
    base: UnknownVtbl,
    activate: usize,
    open_property_store: usize,
    get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HResult,
}

/// What `APOInitSystemEffects` wants to know about the device.
pub struct Endpoint {
    pub properties: ComPtr<PropertyStoreVtbl>,
    pub effect_properties: ComPtr<PropertyStoreVtbl>,
    pub devices: ComPtr<CollectionVtbl>,
}

impl Endpoint {
    /// First active speaker endpoint that has `effect` in its effect chain.
    pub fn find(effect: &Guid) -> Result<Self, HResult> {
        unsafe {
            let enumerator: ComPtr<EnumeratorVtbl> =
                ComPtr::create(&CLSID_MM_DEVICE_ENUMERATOR, &IID_MM_DEVICE_ENUMERATOR)?;
            let active: ComPtr<CollectionVtbl> = ComPtr::from_call(|out| {
                (enumerator.vtbl().enum_endpoints)(
                    enumerator.as_raw(),
                    RENDER,
                    DEVICE_STATE_ACTIVE,
                    out,
                )
            })?;
            let mut count = 0;
            check((active.vtbl().get_count)(active.as_raw(), &mut count))?;
            for index in 0..count {
                let device: ComPtr<DeviceVtbl> =
                    ComPtr::from_call(|out| (active.vtbl().item)(active.as_raw(), index, out))?;
                let mut id = ptr::null_mut();
                check((device.vtbl().get_id)(device.as_raw(), &mut id))?;
                let id = take_task_string(id);
                // "{0.0.0.00000000}.{endpoint GUID}"
                let Some((_, guid)) = id.rsplit_once('.') else {
                    continue;
                };
                if is_speaker_with_effect(guid, effect) {
                    let store = |kind: &str| {
                        Served::create(PropertyStore {
                            path: format!("{RENDER_KEY}\\{guid}\\{kind}"),
                        })
                    };
                    return Ok(Self {
                        properties: store("Properties"),
                        effect_properties: store("FxProperties"),
                        devices: Served::create(SingleDevice { device }),
                    });
                }
            }
        }
        Err(E_NO_ENDPOINT)
    }
}

fn is_speaker_with_effect(endpoint_guid: &str, effect: &Guid) -> bool {
    let wanted = effect.to_string();
    let key = format!("{RENDER_KEY}\\{endpoint_guid}");
    let form_factor = registry::read(&format!("{key}\\Properties"), FORM_FACTOR);
    form_factor == Some(registry::Value::Dword(FORM_FACTOR_SPEAKERS))
        && [
            format!("{key}\\FxProperties"),
            format!("{CHILD_APO_KEY}\\{endpoint_guid}"),
        ]
        .iter()
        .any(|path| registry::has_text(path, &wanted))
}

/// Device list that holds only the endpoint itself.
pub struct SingleDevice {
    device: ComPtr<DeviceVtbl>,
}

impl ServedInterface for SingleDevice {
    type Vtbl = CollectionVtbl;
    const IID: Guid = IID_MM_DEVICE_COLLECTION;
    const VTBL: &'static CollectionVtbl = &CollectionVtbl {
        base: Served::<Self>::UNKNOWN,
        get_count: Self::get_count,
        item: Self::item,
    };
}

impl SingleDevice {
    unsafe extern "system" fn get_count(_this: *mut c_void, count: *mut u32) -> HResult {
        if count.is_null() {
            return E_POINTER;
        }
        *count = 1;
        S_OK
    }

    unsafe extern "system" fn item(
        this: *mut c_void,
        index: u32,
        out: *mut *mut c_void,
    ) -> HResult {
        if out.is_null() {
            return E_POINTER;
        }
        *out = ptr::null_mut();
        if index != 0 {
            return E_INVALIDARG;
        }
        let device = &Served::<Self>::value(this).device;
        (device.vtbl().base.add_ref)(device.as_raw());
        *out = device.as_raw();
        S_OK
    }
}

#[repr(C)]
pub struct PropertyKey {
    format: Guid,
    id: u32,
}

/// PROPVARIANT on 64-bit Windows, limited to the kinds the registry holds.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PropVariant {
    kind: u16,
    _reserved: [u16; 3],
    value: u64,
    pointer: *mut c_void,
}

const _: () = assert!(core::mem::size_of::<PropVariant>() == 24);

const VT_UI4: u16 = 19;
const VT_LPWSTR: u16 = 31;
const VT_BLOB: u16 = 65;
/// Windows stores other kinds as: kind (2 bytes), padding (6 bytes), payload.
const SERIALIZED_HEADER: usize = 8;

impl PropVariant {
    const EMPTY: Self = Self {
        kind: 0,
        _reserved: [0; 3],
        value: 0,
        pointer: ptr::null_mut(),
    };

    fn from_registry(value: &registry::Value) -> Result<Self, HResult> {
        let mut variant = Self::EMPTY;
        match value {
            registry::Value::Dword(number) => {
                variant.kind = VT_UI4;
                variant.value = u64::from(*number);
            }
            registry::Value::Text(text) => {
                let bytes: Vec<u8> = text
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect();
                variant.kind = VT_LPWSTR;
                variant.value = copy_to_task_memory(&bytes)? as u64;
            }
            registry::Value::Binary(bytes) if bytes.len() >= SERIALIZED_HEADER => {
                let payload = &bytes[SERIALIZED_HEADER..];
                let kind = u16::from_le_bytes([bytes[0], bytes[1]]);
                if kind == VT_BLOB {
                    variant.value = payload.len() as u64;
                    variant.pointer = copy_to_task_memory(payload)?;
                } else if payload.len() <= 8 {
                    let mut word = [0; 8];
                    word[..payload.len()].copy_from_slice(payload);
                    variant.value = u64::from_le_bytes(word);
                } else {
                    // Any other long kind would hold a pointer we cannot rebuild.
                    return Ok(variant);
                }
                variant.kind = kind;
            }
            registry::Value::Binary(_) => {}
        }
        Ok(variant)
    }
}

/// Read-only view of one settings key. CMSS-3D must never change the user's settings
/// through the copy the plugin runs.
pub struct PropertyStore {
    path: String,
}

#[repr(C)]
pub struct PropertyStoreVtbl {
    base: UnknownVtbl,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult,
    get_at: unsafe extern "system" fn(*mut c_void, u32, *mut PropertyKey) -> HResult,
    get_value:
        unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> HResult,
    set_value:
        unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const PropVariant) -> HResult,
    commit: unsafe extern "system" fn(*mut c_void) -> HResult,
}

impl ServedInterface for PropertyStore {
    type Vtbl = PropertyStoreVtbl;
    const IID: Guid = IID_PROPERTY_STORE;
    const VTBL: &'static PropertyStoreVtbl = &PropertyStoreVtbl {
        base: Served::<Self>::UNKNOWN,
        get_count: Self::get_count,
        get_at: Self::get_at,
        get_value: Self::get_value,
        set_value: Self::set_value,
        commit: Self::commit,
    };
}

impl PropertyStore {
    unsafe extern "system" fn get_count(_this: *mut c_void, count: *mut u32) -> HResult {
        if count.is_null() {
            return E_POINTER;
        }
        *count = 0;
        S_OK
    }

    unsafe extern "system" fn get_at(_: *mut c_void, _: u32, _: *mut PropertyKey) -> HResult {
        E_NOTIMPL
    }

    unsafe extern "system" fn get_value(
        this: *mut c_void,
        key: *const PropertyKey,
        out: *mut PropVariant,
    ) -> HResult {
        if key.is_null() || out.is_null() {
            return E_POINTER;
        }
        *out = PropVariant::EMPTY;
        let name = format!("{},{}", (*key).format, (*key).id);
        // A missing value is an empty variant with S_OK, as in the store of Windows.
        let Some(value) = registry::read(&Served::<Self>::value(this).path, &name) else {
            return S_OK;
        };
        match PropVariant::from_registry(&value) {
            Ok(variant) => {
                *out = variant;
                S_OK
            }
            Err(hr) => hr,
        }
    }

    unsafe extern "system" fn set_value(
        _: *mut c_void,
        _: *const PropertyKey,
        _: *const PropVariant,
    ) -> HResult {
        S_OK
    }

    unsafe extern "system" fn commit(_: *mut c_void) -> HResult {
        S_OK
    }
}

/// Read-only access to HKEY_LOCAL_MACHINE.
mod registry {
    use core::ffi::c_void;
    use core::ptr;

    const HKEY_LOCAL_MACHINE: *mut c_void = 0x8000_0002_u32 as i32 as isize as *mut c_void;
    const KEY_QUERY_VALUE: u32 = 0x0001;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    const REG_SZ: u32 = 1;
    const REG_BINARY: u32 = 3;
    const REG_DWORD: u32 = 4;
    const MAX_NAME_CHARS: usize = 16_384;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            key: *mut c_void,
            path: *const u16,
            options: u32,
            access: u32,
            result: *mut *mut c_void,
        ) -> i32;
        fn RegCloseKey(key: *mut c_void) -> i32;
        fn RegQueryValueExW(
            key: *mut c_void,
            name: *const u16,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            bytes: *mut u32,
        ) -> i32;
        fn RegEnumValueW(
            key: *mut c_void,
            index: u32,
            name: *mut u16,
            name_chars: *mut u32,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            bytes: *mut u32,
        ) -> i32;
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum Value {
        Dword(u32),
        Text(String),
        Binary(Vec<u8>),
    }

    struct Key(*mut c_void);

    impl Key {
        fn open(path: &str) -> Option<Self> {
            let mut key = ptr::null_mut();
            let status = unsafe {
                RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    to_wide(path).as_ptr(),
                    0,
                    KEY_QUERY_VALUE | KEY_WOW64_64KEY,
                    &mut key,
                )
            };
            (status == 0).then_some(Self(key))
        }

        fn read(&self, name: &[u16]) -> Option<Value> {
            let query = |kind: &mut u32, data: *mut u8, bytes: &mut u32| unsafe {
                RegQueryValueExW(self.0, name.as_ptr(), ptr::null_mut(), kind, data, bytes) == 0
            };
            let (mut kind, mut bytes) = (0, 0);
            if !query(&mut kind, ptr::null_mut(), &mut bytes) {
                return None;
            }
            let mut data = vec![0u8; bytes as usize];
            if !query(&mut kind, data.as_mut_ptr(), &mut bytes) {
                return None;
            }
            data.truncate(bytes as usize);
            match kind {
                REG_DWORD => Some(Value::Dword(u32::from_le_bytes(data.try_into().ok()?))),
                REG_SZ => {
                    let units: Vec<u16> = data
                        .chunks_exact(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                        .take_while(|&unit| unit != 0)
                        .collect();
                    Some(Value::Text(String::from_utf16_lossy(&units)))
                }
                REG_BINARY => Some(Value::Binary(data)),
                _ => None,
            }
        }

        fn names(&self) -> Vec<Vec<u16>> {
            let mut buffer = vec![0u16; MAX_NAME_CHARS];
            (0..)
                .map_while(|index| {
                    let mut chars = MAX_NAME_CHARS as u32;
                    let status = unsafe {
                        RegEnumValueW(
                            self.0,
                            index,
                            buffer.as_mut_ptr(),
                            &mut chars,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                        )
                    };
                    // Includes the terminating NUL.
                    (status == 0).then(|| buffer[..=chars as usize].to_vec())
                })
                .collect()
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    fn to_wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn read(path: &str, name: &str) -> Option<Value> {
        Key::open(path)?.read(&to_wide(name))
    }

    /// Whether any value of the key is this text, ignoring case.
    pub fn has_text(path: &str, wanted: &str) -> bool {
        let Some(key) = Key::open(path) else {
            return false;
        };
        key.names().iter().any(|name| {
            matches!(key.read(name), Some(Value::Text(text)) if text.eq_ignore_ascii_case(wanted))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_values_become_the_matching_property_kinds() {
        let convert = |value| PropVariant::from_registry(&value).unwrap();
        let number = convert(registry::Value::Dword(1599));
        assert_eq!((number.kind, number.value), (VT_UI4, 1599));

        // VT_BOOL true as Windows stores it.
        let stored = vec![0x0B, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
        let boolean = convert(registry::Value::Binary(stored));
        assert_eq!((boolean.kind, boolean.value), (11, 1));

        let blob = convert(registry::Value::Binary(vec![
            65, 0, 0, 0, 1, 0, 0, 0, 7, 8, 9,
        ]));
        assert_eq!((blob.kind, blob.value), (VT_BLOB, 3));
        let copied = unsafe { core::slice::from_raw_parts(blob.pointer.cast::<u8>(), 3) };
        assert_eq!(copied, [7, 8, 9]);

        let text = convert(registry::Value::Text("{ab}".into()));
        assert_eq!(text.kind, VT_LPWSTR);
        assert_eq!(unsafe { take_task_string(text.value as *mut u16) }, "{ab}");

        assert_eq!(convert(registry::Value::Binary(vec![1, 2])).kind, 0);
    }

    #[test]
    fn registry_reads_known_windows_values() {
        let path = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert!(matches!(
            registry::read(path, "CurrentMajorVersionNumber"),
            Some(registry::Value::Dword(10..))
        ));
        let Some(registry::Value::Text(root)) = registry::read(path, "SystemRoot") else {
            panic!("SystemRoot is missing");
        };
        assert!(registry::has_text(path, &root.to_uppercase()));
        assert!(!registry::has_text(path, "no such text"));
        assert_eq!(registry::read("SOFTWARE\\no such key", "x"), None);
    }
}
