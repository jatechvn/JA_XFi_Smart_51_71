//! The few COM and Windows declarations needed to host an audio processing object (APO).

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{fence, AtomicU32, Ordering};

pub type HResult = i32;

pub const S_OK: HResult = 0;
pub const S_FALSE: HResult = 1;
pub const E_NOTIMPL: HResult = 0x8000_4001_u32 as i32;
pub const E_NOINTERFACE: HResult = 0x8000_4002_u32 as i32;
pub const E_POINTER: HResult = 0x8000_4003_u32 as i32;
pub const E_INVALIDARG: HResult = 0x8007_0057_u32 as i32;
pub const E_OUTOFMEMORY: HResult = 0x8007_000E_u32 as i32;

const COINIT_MULTITHREADED: u32 = 0;
const CLSCTX_INPROC_SERVER: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl Guid {
    /// `Guid::from_u128(0x00000000_0000_0000_C000_000000000046)`
    pub const fn from_u128(value: u128) -> Self {
        Self {
            data1: (value >> 96) as u32,
            data2: (value >> 80) as u16,
            data3: (value >> 64) as u16,
            data4: (value as u64).to_be_bytes(),
        }
    }
}

impl core::fmt::Display for Guid {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let d = &self.data4;
        write!(
            f,
            "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
            self.data1, self.data2, self.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
        )
    }
}

pub const IID_IUNKNOWN: Guid = Guid::from_u128(0x00000000_0000_0000_C000_000000000046);

#[repr(C)]
pub struct UnknownVtbl {
    pub query_interface:
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    pub release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> HResult;
    fn CoUninitialize();
    fn CoCreateInstance(
        clsid: *const Guid,
        outer: *mut c_void,
        context: u32,
        iid: *const Guid,
        object: *mut *mut c_void,
    ) -> HResult;
    fn CoTaskMemAlloc(bytes: usize) -> *mut c_void;
    fn CoTaskMemFree(memory: *mut c_void);
}

pub fn check(hr: HResult) -> Result<(), HResult> {
    if hr < 0 {
        Err(hr)
    } else {
        Ok(())
    }
}

/// Keeps this thread, and with it the process, in the multithreaded apartment.
pub struct Apartment;

impl Apartment {
    pub fn enter() -> Result<Self, HResult> {
        check(unsafe { CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED) })?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

/// Owns one reference to a COM interface whose vtable starts with `UnknownVtbl`.
pub struct ComPtr<V> {
    raw: *mut *const V,
}

impl<V> ComPtr<V> {
    /// Takes over the reference that `raw` holds.
    ///
    /// # Safety
    /// `raw` must be a valid pointer to an interface with the vtable layout `V`.
    unsafe fn from_raw(raw: *mut c_void) -> Result<Self, HResult> {
        if raw.is_null() {
            return Err(E_POINTER);
        }
        Ok(Self { raw: raw.cast() })
    }

    /// # Safety
    /// `V` must be the vtable layout of the interface `iid`.
    pub unsafe fn create(clsid: &Guid, iid: &Guid) -> Result<Self, HResult> {
        let mut raw = ptr::null_mut();
        check(CoCreateInstance(
            clsid,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            iid,
            &mut raw,
        ))?;
        Self::from_raw(raw)
    }

    /// # Safety
    /// `W` must be the vtable layout of the interface `iid`.
    pub unsafe fn query<W>(&self, iid: &Guid) -> Result<ComPtr<W>, HResult> {
        let unknown = &*(*self.raw).cast::<UnknownVtbl>();
        let mut raw = ptr::null_mut();
        check((unknown.query_interface)(self.as_raw(), iid, &mut raw))?;
        ComPtr::from_raw(raw)
    }

    /// Wraps the result of a call that returns an interface through an out pointer.
    ///
    /// # Safety
    /// `V` must be the vtable layout of the interface that `call` returns.
    pub unsafe fn from_call(
        call: impl FnOnce(*mut *mut c_void) -> HResult,
    ) -> Result<Self, HResult> {
        let mut raw = ptr::null_mut();
        check(call(&mut raw))?;
        Self::from_raw(raw)
    }

    pub fn as_raw(&self) -> *mut c_void {
        self.raw.cast()
    }

    pub fn vtbl(&self) -> &V {
        unsafe { &**self.raw }
    }
}

impl<V> Drop for ComPtr<V> {
    fn drop(&mut self) {
        unsafe {
            let unknown = &*(*self.raw).cast::<UnknownVtbl>();
            (unknown.release)(self.as_raw());
        }
    }
}

/// An interface implemented here and handed to the APO.
pub trait ServedInterface: Sized + 'static {
    type Vtbl: 'static;
    const IID: Guid;
    const VTBL: &'static Self::Vtbl;
}

/// Heap object behind such an interface. COM code may keep references longer than we
/// do, so it lives until the last one is released.
#[repr(C)]
pub struct Served<T: ServedInterface> {
    vtbl: *const T::Vtbl,
    refs: AtomicU32,
    pub value: T,
}

impl<T: ServedInterface> Served<T> {
    pub fn create(value: T) -> ComPtr<T::Vtbl> {
        let object = Box::new(Self {
            vtbl: T::VTBL,
            refs: AtomicU32::new(1),
            value,
        });
        ComPtr {
            raw: Box::into_raw(object).cast(),
        }
    }

    /// # Safety
    /// `this` must come from `Served::<T>::create` and still be referenced.
    pub unsafe fn value<'a>(this: *mut c_void) -> &'a T {
        &(*this.cast::<Self>()).value
    }

    pub const UNKNOWN: UnknownVtbl = UnknownVtbl {
        query_interface: Self::query_interface,
        add_ref: Self::add_ref,
        release: Self::release,
    };

    unsafe extern "system" fn query_interface(
        this: *mut c_void,
        iid: *const Guid,
        object: *mut *mut c_void,
    ) -> HResult {
        if iid.is_null() || object.is_null() {
            return E_POINTER;
        }
        if *iid != IID_IUNKNOWN && *iid != T::IID {
            *object = ptr::null_mut();
            return E_NOINTERFACE;
        }
        Self::add_ref(this);
        *object = this;
        S_OK
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        (*this.cast::<Self>()).refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        let left = (*this.cast::<Self>()).refs.fetch_sub(1, Ordering::Release) - 1;
        if left == 0 {
            // Pairs with the releases above: no other thread touches the object any more.
            fence(Ordering::Acquire);
            drop(Box::from_raw(this.cast::<Self>()));
        }
        left
    }
}

/// Copies `bytes` into memory that the receiver frees with `CoTaskMemFree`.
pub fn copy_to_task_memory(bytes: &[u8]) -> Result<*mut c_void, HResult> {
    unsafe {
        let memory = CoTaskMemAlloc(bytes.len().max(1));
        if memory.is_null() {
            return Err(E_OUTOFMEMORY);
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), memory.cast(), bytes.len());
        Ok(memory)
    }
}

/// Reads and frees a UTF-16 string returned by COM.
///
/// # Safety
/// `text` must be null or a NUL-terminated string from the COM task allocator.
pub unsafe fn take_task_string(text: *mut u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut len = 0;
    while *text.add(len) != 0 {
        len += 1;
    }
    let result = String::from_utf16_lossy(core::slice::from_raw_parts(text, len));
    CoTaskMemFree(text.cast());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guids_use_the_registry_spelling() {
        let guid = Guid::from_u128(0x579065E3_8E95_45A4_975E_05E0B00B2F6E);
        assert_eq!(guid.to_string(), "{579065e3-8e95-45a4-975e-05e0b00b2f6e}");
    }
}
