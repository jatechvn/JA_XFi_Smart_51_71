//! Runs Creative's own CMSS-3D effect as a 2-in, 8-out processor.
//!
//! Windows applies CMSS-3D per stream, and it only spreads streams that arrive with two
//! channels. Players that open an 8-channel stream and fill just FL/FR get nothing from it,
//! so the plugin hands it those two channels again.

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use xfi_shared_ipc::NUM_CHANNELS;

use crate::com::{
    check, Apartment, ComPtr, Guid, HResult, Served, ServedInterface, UnknownVtbl, E_INVALIDARG,
    E_POINTER, S_FALSE, S_OK,
};
use crate::endpoint::Endpoint;
use crate::stereo_upmix::{StereoUpmixer, UpmixBlock, MAX_BLOCK};

/// "CAPOContainerLFX" in Creative's UDAAPO64.dll.
const CLSID_CMSS_CONTAINER: Guid = Guid::from_u128(0x579065E3_8E95_45A4_975E_05E0B00B2F6E);

const IID_APO: Guid = Guid::from_u128(0xFD7F2B29_24D0_4B5C_B177_592C39F9CA10);
const IID_APO_CONFIGURATION: Guid = Guid::from_u128(0x0E5ED805_ABA6_49C3_8F9A_2B8C889C4FA8);
const IID_APO_RT: Guid = Guid::from_u128(0x9E1D6A6D_DDBC_4E95_A4C7_AD64BA37846C);
const IID_MEDIA_TYPE: Guid = Guid::from_u128(0x4E997F73_B71F_4798_873B_ED7DFCF15B4D);
const SUBTYPE_FLOAT: Guid = Guid::from_u128(0x00000003_0000_0010_8000_00AA00389B71);

const STEREO_MASK: u32 = 0x3;
/// FL FR FC LFE BL BR SL SR, the channel order of the plugin.
const SURROUND_71_MASK: u32 = 0x63F;

const BUFFER_EXTERNAL: i32 = 1;
const BUFFER_VALID: u32 = 1;
const DESCRIPTOR_SIGNATURE: u32 = 0x4143_4453; // 'ACDS'
const PROPERTY_SIGNATURE: u32 = 0x4143_5053; // 'ACPS'

#[repr(C)]
struct ApoVtbl {
    base: UnknownVtbl,
    reset: usize,
    get_latency: usize,
    get_registration: usize,
    initialize: unsafe extern "system" fn(*mut c_void, u32, *const c_void) -> HResult,
    is_input_supported:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut *mut c_void) -> i32,
}

#[repr(C)]
struct ApoConfigurationVtbl {
    base: UnknownVtbl,
    lock: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *const *const ConnectionDescriptor,
        u32,
        *const *const ConnectionDescriptor,
    ) -> HResult,
    unlock: unsafe extern "system" fn(*mut c_void) -> HResult,
}

#[repr(C)]
struct ApoRtVtbl {
    base: UnknownVtbl,
    process: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *const *const ConnectionProperty,
        u32,
        *const *mut ConnectionProperty,
    ),
}

#[repr(C)]
struct InitSystemEffects {
    size: u32,
    clsid: Guid,
    properties: *mut c_void,
    effect_properties: *mut c_void,
    reserved: *mut c_void,
    devices: *mut c_void,
}

#[repr(C)]
struct ConnectionDescriptor {
    buffer_type: i32,
    buffer: *mut f32,
    max_frames: u32,
    format: *mut c_void,
    signature: u32,
}

#[repr(C)]
struct ConnectionProperty {
    buffer: *mut f32,
    valid_frames: u32,
    buffer_flags: u32,
    signature: u32,
}

const _: () = assert!(size_of::<InitSystemEffects>() == 56);
const _: () = assert!(size_of::<ConnectionDescriptor>() == 40);
const _: () = assert!(size_of::<ConnectionProperty>() == 24);

/// WAVEFORMATEXTENSIBLE, which Windows packs without padding.
#[repr(C, packed)]
#[derive(Clone, Copy)]
struct WaveFormat {
    tag: u16,
    channels: u16,
    sample_rate: u32,
    bytes_per_second: u32,
    block_align: u16,
    bits: u16,
    extra_bytes: u16,
    valid_bits: u16,
    channel_mask: u32,
    subtype: Guid,
}

const _: () = assert!(size_of::<WaveFormat>() == 40);

impl WaveFormat {
    fn float(channels: u16, sample_rate: u32, channel_mask: u32) -> Self {
        let block_align = channels * 4;
        Self {
            tag: 0xFFFE,
            channels,
            sample_rate,
            bytes_per_second: sample_rate * u32::from(block_align),
            block_align,
            bits: 32,
            extra_bytes: 22,
            valid_bits: 32,
            channel_mask,
            subtype: SUBTYPE_FLOAT,
        }
    }

    fn as_bytes(&self) -> &[u8; size_of::<Self>()] {
        // Packed plain data: every byte is initialized.
        unsafe { &*(self as *const Self).cast() }
    }
}

#[repr(C)]
struct UncompressedFormat {
    subtype: Guid,
    channels: u32,
    bytes_per_sample: u32,
    valid_bits: u32,
    frames_per_second: f32,
    channel_mask: u32,
}

struct MediaType {
    format: WaveFormat,
}

#[repr(C)]
struct MediaTypeVtbl {
    base: UnknownVtbl,
    is_compressed: unsafe extern "system" fn(*mut c_void, *mut i32) -> HResult,
    is_equal: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u32) -> HResult,
    get_audio_format: unsafe extern "system" fn(*mut c_void) -> *const WaveFormat,
    get_uncompressed: unsafe extern "system" fn(*mut c_void, *mut UncompressedFormat) -> HResult,
}

impl ServedInterface for MediaType {
    type Vtbl = MediaTypeVtbl;
    const IID: Guid = IID_MEDIA_TYPE;
    const VTBL: &'static MediaTypeVtbl = &MediaTypeVtbl {
        base: Served::<Self>::UNKNOWN,
        is_compressed: Self::is_compressed,
        is_equal: Self::is_equal,
        get_audio_format: Self::get_audio_format,
        get_uncompressed: Self::get_uncompressed,
    };
}

impl MediaType {
    /// Same major type and same format type.
    const EQUAL_TYPES: u32 = 0x3;
    const EQUAL_EVERYTHING: u32 = 0xF;

    unsafe extern "system" fn is_compressed(_this: *mut c_void, compressed: *mut i32) -> HResult {
        if compressed.is_null() {
            return E_POINTER;
        }
        *compressed = 0;
        S_OK
    }

    unsafe extern "system" fn is_equal(
        this: *mut c_void,
        other: *mut c_void,
        flags: *mut u32,
    ) -> HResult {
        if other.is_null() || flags.is_null() {
            return E_POINTER;
        }
        let other_vtbl = &**other.cast::<*const MediaTypeVtbl>();
        let other_format = (other_vtbl.get_audio_format)(other);
        if other_format.is_null() {
            return E_INVALIDARG;
        }
        // The object may be Windows' own and hold only a short PCM header.
        let extra = ptr::read_unaligned(ptr::addr_of!((*other_format).extra_bytes));
        let own = &Served::<Self>::value(this).format;
        let same = extra == own.extra_bytes
            && ptr::read_unaligned(other_format).as_bytes() == own.as_bytes();
        if same {
            *flags = Self::EQUAL_EVERYTHING;
            S_OK
        } else {
            *flags = Self::EQUAL_TYPES;
            S_FALSE
        }
    }

    unsafe extern "system" fn get_audio_format(this: *mut c_void) -> *const WaveFormat {
        &Served::<Self>::value(this).format
    }

    unsafe extern "system" fn get_uncompressed(
        this: *mut c_void,
        out: *mut UncompressedFormat,
    ) -> HResult {
        if out.is_null() {
            return E_POINTER;
        }
        let format = Served::<Self>::value(this).format;
        *out = UncompressedFormat {
            subtype: format.subtype,
            channels: u32::from(format.channels),
            bytes_per_sample: 4,
            valid_bits: u32::from(format.valid_bits),
            frames_per_second: format.sample_rate as f32,
            channel_mask: format.channel_mask,
        };
        S_OK
    }
}

/// SSE code in the effect expects aligned audio.
#[repr(C, align(64))]
struct AlignedAudio<const SAMPLES: usize>([f32; SAMPLES]);

/// The effect keeps the addresses of these buffers, so they live in one fixed box.
struct Buffers {
    input: AlignedAudio<{ MAX_BLOCK * 2 }>,
    output: AlignedAudio<{ MAX_BLOCK * NUM_CHANNELS }>,
}

pub struct CmssUpmixer {
    // Dropped in this order: interfaces first, then what they may still point to.
    realtime: ComPtr<ApoRtVtbl>,
    configuration: ComPtr<ApoConfigurationVtbl>,
    _formats: [ComPtr<MediaTypeVtbl>; 2],
    _endpoint: Endpoint,
    buffers: *mut Buffers,
}

// The effect runs in the multithreaded apartment, where any thread may call it. Only one
// does at a time: the loader hands the whole object over.
unsafe impl Send for CmssUpmixer {}

impl CmssUpmixer {
    /// Slow (loads a DLL, reads the registry), so never call it from the audio callback.
    /// The apartment shows that the calling thread has initialized COM.
    pub fn load(_apartment: &Apartment, sample_rate: u32) -> Result<Self, HResult> {
        let endpoint = Endpoint::find(&CLSID_CMSS_CONTAINER)?;
        let media_type = |channels, mask| {
            Served::create(MediaType {
                format: WaveFormat::float(channels, sample_rate, mask),
            })
        };
        let stereo = media_type(2, STEREO_MASK);
        let surround = media_type(NUM_CHANNELS as u16, SURROUND_71_MASK);

        unsafe {
            let apo: ComPtr<ApoVtbl> = ComPtr::create(&CLSID_CMSS_CONTAINER, &IID_APO)?;
            let init = InitSystemEffects {
                size: size_of::<InitSystemEffects>() as u32,
                clsid: CLSID_CMSS_CONTAINER,
                properties: endpoint.properties.as_raw(),
                effect_properties: endpoint.effect_properties.as_raw(),
                reserved: ptr::null_mut(),
                devices: endpoint.devices.as_raw(),
            };
            check((apo.vtbl().initialize)(
                apo.as_raw(),
                init.size,
                ptr::addr_of!(init).cast(),
            ))?;
            // S_FALSE offers another format instead: this card or sample rate has no upmix.
            let mut suggestion = ptr::null_mut();
            let supported = (apo.vtbl().is_input_supported)(
                apo.as_raw(),
                surround.as_raw(),
                stereo.as_raw(),
                &mut suggestion,
            );
            if !suggestion.is_null() {
                let unknown = &**suggestion.cast::<*const UnknownVtbl>();
                (unknown.release)(suggestion);
            }
            check(supported)?;
            if supported != S_OK {
                return Err(E_INVALIDARG);
            }

            let realtime = apo.query::<ApoRtVtbl>(&IID_APO_RT)?;
            let configuration = apo.query::<ApoConfigurationVtbl>(&IID_APO_CONFIGURATION)?;
            let buffers = Box::into_raw(Box::new(Buffers {
                input: AlignedAudio([0.0; MAX_BLOCK * 2]),
                output: AlignedAudio([0.0; MAX_BLOCK * NUM_CHANNELS]),
            }));
            let connection = |buffer: *mut f32, format: *mut c_void| ConnectionDescriptor {
                buffer_type: BUFFER_EXTERNAL,
                buffer,
                max_frames: MAX_BLOCK as u32,
                format,
                signature: DESCRIPTOR_SIGNATURE,
            };
            let input = connection(ptr::addr_of_mut!((*buffers).input).cast(), stereo.as_raw());
            let output = connection(
                ptr::addr_of_mut!((*buffers).output).cast(),
                surround.as_raw(),
            );
            let locked = (configuration.vtbl().lock)(
                configuration.as_raw(),
                1,
                &ptr::addr_of!(input),
                1,
                &ptr::addr_of!(output),
            );
            if let Err(hr) = check(locked) {
                drop(Box::from_raw(buffers));
                return Err(hr);
            }
            Ok(Self {
                realtime,
                configuration,
                _formats: [stereo, surround],
                _endpoint: endpoint,
                buffers,
            })
        }
    }
}

impl StereoUpmixer for CmssUpmixer {
    fn process(&mut self, left: &[f32], right: &[f32], out: &mut UpmixBlock) {
        let frames = left.len().min(right.len()).min(MAX_BLOCK);
        if frames == 0 {
            return;
        }
        unsafe {
            let input = ptr::addr_of_mut!((*self.buffers).input).cast::<f32>();
            let output = ptr::addr_of_mut!((*self.buffers).output).cast::<f32>();
            for (i, (l, r)) in left.iter().zip(right).take(frames).enumerate() {
                *input.add(i * 2) = *l;
                *input.add(i * 2 + 1) = *r;
            }
            // An effect that reports "silent" may leave the old samples in place.
            ptr::write_bytes(output, 0, frames * NUM_CHANNELS);
            let property = |buffer: *mut f32| ConnectionProperty {
                buffer,
                valid_frames: frames as u32,
                buffer_flags: BUFFER_VALID,
                signature: PROPERTY_SIGNATURE,
            };
            let source = property(input);
            let mut target = property(output);
            (self.realtime.vtbl().process)(
                self.realtime.as_raw(),
                1,
                &ptr::addr_of!(source),
                1,
                &ptr::addr_of_mut!(target),
            );
            for (i, frame) in out.iter_mut().take(frames).enumerate() {
                for (ch, sample) in frame.iter_mut().enumerate() {
                    let value = *output.add(i * NUM_CHANNELS + ch);
                    // One NaN would stay in the limiter and mute the music for good.
                    *sample = if value.is_finite() { value } else { 0.0 };
                }
            }
        }
    }
}

impl Drop for CmssUpmixer {
    fn drop(&mut self) {
        unsafe {
            (self.configuration.vtbl().unlock)(self.configuration.as_raw());
            drop(Box::from_raw(self.buffers));
        }
    }
}

/// Needs a Creative card with CMSS-3D switched on and Windows set to 7.1. They play nothing:
/// `cargo test -p xfi_smart_51_71 -- --ignored`
#[cfg(test)]
mod live_tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn noise(frames: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        (0..frames)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state as f32 / u32::MAX as f32 - 0.5) * 0.2
            })
            .collect()
    }

    fn run(
        upmixer: &mut CmssUpmixer,
        left: &[f32],
        right: &[f32],
        block: impl Fn(usize) -> usize,
    ) -> Vec<[f32; NUM_CHANNELS]> {
        let mut out = [[0.0; NUM_CHANNELS]; MAX_BLOCK];
        let mut all = Vec::with_capacity(left.len());
        let mut start = 0;
        for call in 0.. {
            let end = (start + block(call)).min(left.len());
            upmixer.process(&left[start..end], &right[start..end], &mut out);
            all.extend_from_slice(&out[..end - start]);
            start = end;
            if start == left.len() {
                break;
            }
        }
        all
    }

    fn rms(frames: &[[f32; NUM_CHANNELS]]) -> [f32; NUM_CHANNELS] {
        core::array::from_fn(|ch| {
            let sum: f32 = frames.iter().map(|f| f[ch] * f[ch]).sum();
            (sum / frames.len() as f32).sqrt()
        })
    }

    #[test]
    #[ignore = "needs a Creative card with CMSS-3D"]
    fn output_matches_what_windows_plays() {
        let apartment = Apartment::enter().unwrap();
        let mut upmixer = CmssUpmixer::load(&apartment, RATE).unwrap();
        let left = noise(144_000, 1);
        let inverted: Vec<f32> = left.iter().map(|s| -s).collect();
        let input = rms(&left.iter().map(|&s| [s; NUM_CHANNELS]).collect::<Vec<_>>())[0];
        // Recorded from the speakers' mix while Windows upmixed a real 2-channel stream.
        for (right, wanted) in [
            (
                &left,
                [0.711, 0.711, 1.662, 0.0, 0.098, 0.098, 0.048, 0.048],
            ),
            (
                &inverted,
                [0.709, 0.709, 0.0, 0.0, 0.194, 0.194, 0.095, 0.095],
            ),
        ] {
            let out = run(&mut upmixer, &left, right, |_| MAX_BLOCK);
            let gains = rms(&out[24_000..]).map(|level| level / input);
            for (gain, wanted) in gains.iter().zip(wanted) {
                assert!((gain - wanted).abs() <= 0.03 * wanted + 0.002, "{gains:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs a Creative card with CMSS-3D"]
    fn block_length_does_not_change_the_sound() {
        let apartment = Apartment::enter().unwrap();
        let (left, right) = (noise(96_000, 1), noise(96_000, 2));
        let mut reference = CmssUpmixer::load(&apartment, RATE).unwrap();
        let wanted = run(&mut reference, &left, &right, |_| MAX_BLOCK);
        for block in [1, 64, 128, 441] {
            let mut upmixer = CmssUpmixer::load(&apartment, RATE).unwrap();
            let out = run(&mut upmixer, &left, &right, |_| block);
            assert!(out == wanted, "differs with blocks of {block}");
        }
        let mut upmixer = CmssUpmixer::load(&apartment, RATE).unwrap();
        let out = run(&mut upmixer, &left, &right, |call| {
            1 + call * 97 % MAX_BLOCK
        });
        assert!(out == wanted, "differs with mixed blocks");
    }

    #[test]
    #[ignore = "needs a Creative card with CMSS-3D"]
    fn sample_rates_either_load_or_fail_cleanly() {
        let apartment = Apartment::enter().unwrap();
        for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
            match CmssUpmixer::load(&apartment, rate) {
                Ok(mut upmixer) => {
                    let left = noise(rate as usize, 1);
                    let out = run(&mut upmixer, &left, &left, |_| MAX_BLOCK);
                    eprintln!("{rate}: {:?}", rms(&out[rate as usize / 2..]));
                }
                Err(hr) => eprintln!("{rate}: 0x{hr:08X}"),
            }
        }
    }

    #[test]
    #[ignore = "needs a Creative card with CMSS-3D"]
    fn loads_and_unloads_repeatedly() {
        let apartment = Apartment::enter().unwrap();
        let left = noise(4_800, 1);
        for _ in 0..100 {
            let mut upmixer = CmssUpmixer::load(&apartment, RATE).unwrap();
            run(&mut upmixer, &left, &left, |_| MAX_BLOCK);
        }
    }
}
