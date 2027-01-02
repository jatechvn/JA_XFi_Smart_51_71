use core::mem::{align_of, size_of};
use core::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering};

pub mod config;
pub mod shm;

pub const SHM_NAME_GLOBAL: &str = "Global\\JA_XFi_Smart_51_71_SHM_V2";
pub const SHM_NAME_LOCAL: &str = "Local\\JA_XFi_Smart_51_71_SHM_V2";
pub const ENV_SHM_NAME: &str = "JA_XFI_SHM_NAME";
pub const ENV_SHM_DISABLE: &str = "JA_XFI_SHM_DISABLE";

pub const SHM_MAGIC: u32 = 0x5846_3537; // "XF57"
pub const SHM_VERSION: u32 = 2; // v2: single AtomicU64 packed control + init_state + instance publisher
pub const NUM_CHANNELS: usize = 8;
/// Instances beyond this number still work but are not counted.
pub const MAX_COUNTED_INSTANCES: usize = 8;

pub const INIT_UNINIT: u32 = 0;
pub const INIT_IN_PROGRESS: u32 = 1;
pub const INIT_READY: u32 = 2;

pub const DEFAULT_UNLATCH_MS: u32 = 2500;
pub const MIN_UNLATCH_MS: u32 = 200;
pub const MAX_UNLATCH_MS: u32 = 30_000;

pub const DEFAULT_THRESHOLD_DB_X10: i32 = -720; // -72.0 dBFS
pub const MIN_THRESHOLD_DB_X10: i32 = -1200; // -120.0 dBFS
pub const MAX_THRESHOLD_DB_X10: i32 = -120; // -12.0 dBFS

pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 48_000;

pub const CHANNEL_NAMES: [&str; NUM_CHANNELS] = ["FL", "FR", "FC", "LFE", "RL", "RR", "SL", "SR"];

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerRole {
    None = 0,
    AudioService = 1,
    TestHost = 2,
}

impl OwnerRole {
    #[inline]
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::AudioService,
            2 => Self::TestHost,
            _ => Self::None,
        }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlMode {
    Auto = 0,
    Force71Native = 1,
    Force51ToSide = 2,
    Bypass = 3,
}

impl ControlMode {
    #[inline]
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Force71Native,
            2 => Self::Force51ToSide,
            3 => Self::Bypass,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Force71Native => "force_71",
            Self::Force51ToSide => "force_51_side",
            Self::Bypass => "bypass",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "0" => Some(Self::Auto),
            "force_71" | "force71" | "71" | "1" => Some(Self::Force71Native),
            "force_51_side" | "force_51" | "force51" | "51" | "2" => Some(Self::Force51ToSide),
            "bypass" | "off" | "3" => Some(Self::Bypass),
            _ => None,
        }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveState {
    Idle = 0,
    Stereo20 = 1,
    Auto51Redirect = 2,
    Auto71Latched = 3,
    Force71 = 4,
    Force51ToSide = 5,
    Bypass = 6,
    /// Passthrough like `Auto71Latched`, but only the sides carry surround: a 5.1 source
    /// that needs no redirect.
    Auto51Native = 7,
    /// A 2.0 source that CMSS-3D spreads over all speakers.
    Stereo20Upmix = 8,
}

impl ActiveState {
    #[inline]
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Stereo20,
            2 => Self::Auto51Redirect,
            3 => Self::Auto71Latched,
            4 => Self::Force71,
            5 => Self::Force51ToSide,
            6 => Self::Bypass,
            7 => Self::Auto51Native,
            8 => Self::Stereo20Upmix,
            _ => Self::Idle,
        }
    }
}

/// Whether the plugin can spread 2.0 sources over all speakers.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpmixStatus {
    Off = 0,
    Loading = 1,
    Ready = 2,
    /// CMSS-3D is missing or does not accept the current format.
    Unavailable = 3,
}

impl UpmixStatus {
    #[inline]
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Loading,
            2 => Self::Ready,
            3 => Self::Unavailable,
            _ => Self::Off,
        }
    }
}

/// Snapshot of control parameters encoded atomically into a single 64-bit word:
/// - bits  0..2  : `mode` (0..=3)
/// - bits  2..18 : `unlatch_silence_ms` (200..=30000)
/// - bits 18..30 : `threshold_db_x10 - MIN_THRESHOLD_DB_X10` (0..=1080)
/// - bits 30..63 : monotonic sequence counter (33 bits)
/// - bit  63     : `stereo_upmix`. The counter of older versions never got that far, so
///   their control word reads as "off".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlState {
    pub mode: ControlMode,
    pub unlatch_silence_ms: u32,
    pub threshold_db_x10: i32,
    pub stereo_upmix: bool,
    pub seq: u64,
}

impl Default for ControlState {
    fn default() -> Self {
        Self {
            mode: ControlMode::Auto,
            unlatch_silence_ms: DEFAULT_UNLATCH_MS,
            threshold_db_x10: DEFAULT_THRESHOLD_DB_X10,
            stereo_upmix: false,
            seq: 1,
        }
    }
}

#[inline]
pub fn pack_control(
    mode: ControlMode,
    unlatch_silence_ms: u32,
    threshold_db_x10: i32,
    stereo_upmix: bool,
    seq: u64,
) -> u64 {
    let m = (mode as u64) & 0x3;
    let ms = (clamp_unlatch_ms(unlatch_silence_ms) as u64) & 0xFFFF;
    let thresh_off =
        ((clamp_threshold_db_x10(threshold_db_x10) - MIN_THRESHOLD_DB_X10) as u64) & 0xFFF;
    let s = seq & ((1u64 << 33) - 1);
    m | (ms << 2) | (thresh_off << 18) | (s << 30) | (u64::from(stereo_upmix) << 63)
}

#[inline]
pub fn unpack_control(word: u64) -> ControlState {
    let mode = ControlMode::from_u32((word & 0x3) as u32);
    let ms = clamp_unlatch_ms(((word >> 2) & 0xFFFF) as u32);
    let thresh_off = ((word >> 18) & 0xFFF) as i32;
    let thresh_db_x10 = clamp_threshold_db_x10(MIN_THRESHOLD_DB_X10 + thresh_off);
    let seq = (word >> 30) & ((1u64 << 33) - 1);
    ControlState {
        mode,
        unlatch_silence_ms: ms,
        threshold_db_x10: thresh_db_x10,
        stereo_upmix: word >> 63 != 0,
        seq,
    }
}

#[repr(C, align(64))]
pub struct ShmHeader {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    pub struct_size: AtomicU32,
    pub init_state: AtomicU32,
    pub _reserved: u32,
    pub next_instance: AtomicU32,
    pub publisher: AtomicU64,
    /// Process ID of every open instance, 0 = free slot. A killed process never
    /// clears its slot, which a plain counter could not tell.
    pub instance_pids: [AtomicU32; MAX_COUNTED_INSTANCES],
}

#[repr(C, align(64))]
pub struct ShmControl {
    pub control_packed: AtomicU64,
    pub _pad: [u32; 14],
}

#[repr(C, align(64))]
pub struct ShmTelemetryState {
    /// Number of finished telemetry blocks.
    pub heartbeat: AtomicU64,
    pub total_frames: AtomicU64,
    pub active_state: AtomicU32,
    /// 1 while `Auto` passes all channels through, for 7.1 and for 5.1 on the sides.
    pub latched_71: AtomicU32,
    pub redirect_mix_bits: AtomicU32,
    pub sample_rate_hz: AtomicU32,
    pub unlatch_remaining_ms: AtomicU32,
    pub last_block_frames: AtomicU32,
    pub active_ch_mask: AtomicU32,
    /// Low 32 bits of the heartbeat the block being written will end with. Equal
    /// to the heartbeat while no write is in progress.
    pub block_started: AtomicU32,
    /// `UpmixStatus`
    pub upmix_status: AtomicU32,
    /// HRESULT of the last failed load, 0 = none.
    pub upmix_error: AtomicU32,
    pub _pad: [u32; 2],
}

#[repr(C, align(64))]
pub struct ShmMeters {
    pub in_peak_bits: [AtomicU32; NUM_CHANNELS],
    pub out_peak_bits: [AtomicU32; NUM_CHANNELS],
    pub in_rms_bits: [AtomicU32; NUM_CHANNELS],
    pub out_rms_bits: [AtomicU32; NUM_CHANNELS],
}

#[repr(C, align(64))]
pub struct SharedState {
    pub header: ShmHeader,
    pub control: ShmControl,
    pub state: ShmTelemetryState,
    pub meters: ShmMeters,
}

const _: () = assert!(size_of::<ShmHeader>() == 64);
const _: () = assert!(size_of::<ShmControl>() == 64);
const _: () = assert!(size_of::<ShmTelemetryState>() == 64);
const _: () = assert!(size_of::<ShmMeters>() == 128);
const _: () = assert!(size_of::<SharedState>() == 320);
const _: () = assert!(align_of::<SharedState>() == 64);

#[derive(Clone, Copy, Debug)]
pub struct TelemetrySnapshot {
    /// False if a block was being written during the read. The telemetry can then
    /// mix that block with the one before; the control fields are always valid.
    pub is_complete: bool,
    pub host_pid: u32,
    pub owner_role: OwnerRole,
    pub active_instances: u32,
    pub mode: ControlMode,
    pub unlatch_silence_ms: u32,
    pub threshold_db_x10: i32,
    pub stereo_upmix: bool,
    pub control_seq: u64,
    pub heartbeat: u64,
    pub total_frames: u64,
    pub active_state: ActiveState,
    pub latched_71: bool,
    pub redirect_mix: f32,
    pub sample_rate_hz: u32,
    pub unlatch_remaining_ms: u32,
    pub last_block_frames: u32,
    pub active_ch_mask: u32,
    pub upmix_status: UpmixStatus,
    pub upmix_error: u32,
    pub in_peak: [f32; NUM_CHANNELS],
    pub out_peak: [f32; NUM_CHANNELS],
    pub in_rms: [f32; NUM_CHANNELS],
    pub out_rms: [f32; NUM_CHANNELS],
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            is_complete: true,
            host_pid: 0,
            owner_role: OwnerRole::None,
            active_instances: 0,
            mode: ControlMode::Auto,
            unlatch_silence_ms: DEFAULT_UNLATCH_MS,
            threshold_db_x10: DEFAULT_THRESHOLD_DB_X10,
            stereo_upmix: false,
            control_seq: 0,
            heartbeat: 0,
            total_frames: 0,
            active_state: ActiveState::Idle,
            latched_71: false,
            redirect_mix: 1.0,
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            unlatch_remaining_ms: 0,
            last_block_frames: 0,
            active_ch_mask: 0,
            upmix_status: UpmixStatus::Off,
            upmix_error: 0,
            in_peak: [0.0; NUM_CHANNELS],
            out_peak: [0.0; NUM_CHANNELS],
            in_rms: [0.0; NUM_CHANNELS],
            out_rms: [0.0; NUM_CHANNELS],
        }
    }
}

#[inline]
pub fn clamp_unlatch_ms(ms: u32) -> u32 {
    ms.clamp(MIN_UNLATCH_MS, MAX_UNLATCH_MS)
}

#[inline]
pub fn clamp_threshold_db_x10(db_x10: i32) -> i32 {
    db_x10.clamp(MIN_THRESHOLD_DB_X10, MAX_THRESHOLD_DB_X10)
}

#[inline]
pub fn db_x10_to_linear(db_x10: i32) -> f32 {
    let clamped = clamp_threshold_db_x10(db_x10);
    10.0_f32.powf((clamped as f32) / 200.0)
}

#[inline]
pub fn linear_to_db(v: f32) -> f32 {
    if !v.is_finite() || v <= 1.0e-6 {
        -120.0
    } else {
        (20.0 * v.log10()).clamp(-120.0, 24.0)
    }
}

/// Telemetry of one block being written. Dropping it without `finish` leaves the
/// block marked as incomplete.
#[must_use]
pub struct TelemetryBlock<'a> {
    state: &'a ShmTelemetryState,
    number: u64,
}

impl TelemetryBlock<'_> {
    #[inline]
    pub fn finish(self) {
        self.state.heartbeat.store(self.number, Ordering::Release);
    }
}

impl SharedState {
    /// Call before the first telemetry store of a block. Lets readers notice that
    /// they saw parts of two blocks, without any lock in the audio callback.
    #[inline]
    pub fn begin_telemetry_block(&self) -> TelemetryBlock<'_> {
        let state = &self.state;
        let number = state.heartbeat.load(Ordering::Relaxed).wrapping_add(1);
        state.block_started.store(number as u32, Ordering::Relaxed);
        // Keeps the stores of the block behind the marker.
        fence(Ordering::Release);
        TelemetryBlock { state, number }
    }

    /// Number of instances whose process is still running.
    pub fn count_instances(&self) -> u32 {
        let is_open = |slot: &&AtomicU32| shm::is_pid_alive(slot.load(Ordering::Relaxed));
        self.header.instance_pids.iter().filter(is_open).count() as u32
    }

    /// Initializes header, control, and telemetry using a single-initializer CAS state machine.
    /// Returns `Some(true)` if newly initialized by this caller, `Some(false)` if already valid,
    /// or `None` if an incompatible version/size is already present or init timed out.
    pub fn init_if_needed(&self, cfg: &config::PersistedConfig) -> Option<bool> {
        let mut spins = 0u32;
        loop {
            let st = self.header.init_state.load(Ordering::Acquire);
            let version = self.header.version.load(Ordering::Relaxed);
            if version != 0 && version != SHM_VERSION {
                return None;
            }
            if st == INIT_READY {
                if !self.is_valid() {
                    return None;
                }
                return Some(false);
            }
            if st == INIT_IN_PROGRESS {
                spins += 1;
                if spins > 200_000 {
                    return None;
                }
                core::hint::spin_loop();
                continue;
            }
            // Existing layouts and unknown markers must never be rewritten.
            if st != INIT_UNINIT
                || self.header.magic.load(Ordering::Acquire) != 0
                || self.header.version.load(Ordering::Relaxed) != 0
            {
                // An initializer may have published the header after our first load.
                if self.header.init_state.load(Ordering::Acquire) != st {
                    continue;
                }
                return None;
            }
            // Attempt single-initializer claim
            if self
                .header
                .init_state
                .compare_exchange(
                    INIT_UNINIT,
                    INIT_IN_PROGRESS,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            {
                let packed = pack_control(
                    cfg.mode,
                    cfg.unlatch_silence_ms,
                    cfg.threshold_db_x10,
                    cfg.stereo_upmix,
                    1,
                );
                self.control.control_packed.store(packed, Ordering::Release);

                self.state.heartbeat.store(0, Ordering::Relaxed);
                self.state.total_frames.store(0, Ordering::Relaxed);
                self.state
                    .active_state
                    .store(ActiveState::Idle as u32, Ordering::Relaxed);
                self.state.latched_71.store(0, Ordering::Relaxed);
                self.state
                    .redirect_mix_bits
                    .store(1.0_f32.to_bits(), Ordering::Relaxed);
                self.state
                    .sample_rate_hz
                    .store(DEFAULT_SAMPLE_RATE_HZ, Ordering::Relaxed);
                self.state.unlatch_remaining_ms.store(0, Ordering::Relaxed);
                self.state.last_block_frames.store(0, Ordering::Relaxed);
                self.state.active_ch_mask.store(0, Ordering::Relaxed);
                self.state.block_started.store(0, Ordering::Relaxed);
                self.state.upmix_status.store(0, Ordering::Relaxed);
                self.state.upmix_error.store(0, Ordering::Relaxed);

                for ch in 0..NUM_CHANNELS {
                    self.meters.in_peak_bits[ch].store(0, Ordering::Relaxed);
                    self.meters.out_peak_bits[ch].store(0, Ordering::Relaxed);
                    self.meters.in_rms_bits[ch].store(0, Ordering::Relaxed);
                    self.meters.out_rms_bits[ch].store(0, Ordering::Relaxed);
                }

                for slot in &self.header.instance_pids {
                    slot.store(0, Ordering::Relaxed);
                }
                self.header.next_instance.store(0, Ordering::Relaxed);
                self.header.publisher.store(0, Ordering::Relaxed);
                self.header.version.store(SHM_VERSION, Ordering::Relaxed);
                self.header
                    .struct_size
                    .store(size_of::<SharedState>() as u32, Ordering::Relaxed);
                self.header.magic.store(SHM_MAGIC, Ordering::Release);
                self.header.init_state.store(INIT_READY, Ordering::Release);
                return Some(true);
            }
        }
    }

    #[inline]
    pub fn is_valid(&self) -> bool {
        self.header.init_state.load(Ordering::Acquire) == INIT_READY
            && self.header.magic.load(Ordering::Acquire) == SHM_MAGIC
            && self.header.version.load(Ordering::Acquire) == SHM_VERSION
            && self.header.struct_size.load(Ordering::Acquire) == size_of::<SharedState>() as u32
    }

    /// Reads the entire control state consistently in ONE atomic 64-bit Acquire load.
    #[inline]
    pub fn load_control_raw(&self) -> u64 {
        self.control.control_packed.load(Ordering::Acquire)
    }

    #[inline]
    pub fn load_control(&self) -> ControlState {
        unpack_control(self.load_control_raw())
    }

    /// Atomically replaces mode and timings with a bumped sequence number.
    pub fn apply_control(
        &self,
        mode: ControlMode,
        unlatch_silence_ms: u32,
        threshold_db_x10: i32,
    ) -> ControlState {
        self.update_control(|current| ControlState {
            mode,
            unlatch_silence_ms,
            threshold_db_x10,
            ..current
        })
    }

    /// Atomically updates the fields that `f` changes (`seq` is set here), preserving concurrent changes
    /// to untouched fields via a CAS loop on the single 64-bit word.
    pub fn update_control<F>(&self, f: F) -> ControlState
    where
        F: Fn(ControlState) -> ControlState,
    {
        let mut cur = self.control.control_packed.load(Ordering::Acquire);
        loop {
            let cur_state = unpack_control(cur);
            let wanted = f(cur_state);
            let next_seq = cur_state.seq.wrapping_add(1).max(1);
            let next = pack_control(
                wanted.mode,
                wanted.unlatch_silence_ms,
                wanted.threshold_db_x10,
                wanted.stereo_upmix,
                next_seq,
            );
            match self.control.control_packed.compare_exchange_weak(
                cur,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return unpack_control(next),
                Err(actual) => cur = actual,
            }
        }
    }

    /// Control and telemetry of one finished block, see `is_complete`.
    pub fn read_snapshot(&self) -> TelemetrySnapshot {
        let ctrl = self.load_control();
        // First, so that everything below belongs to this block or a newer one.
        let heartbeat = self.state.heartbeat.load(Ordering::Acquire);
        let publisher = self.header.publisher.load(Ordering::Acquire);
        let mut snap = TelemetrySnapshot {
            host_pid: (publisher >> 32) as u32,
            owner_role: OwnerRole::from_u32((publisher as u32) >> 30),
            mode: ctrl.mode,
            unlatch_silence_ms: ctrl.unlatch_silence_ms,
            threshold_db_x10: ctrl.threshold_db_x10,
            stereo_upmix: ctrl.stereo_upmix,
            control_seq: ctrl.seq,
            heartbeat,
            total_frames: self.state.total_frames.load(Ordering::Relaxed),
            active_state: ActiveState::from_u32(self.state.active_state.load(Ordering::Relaxed)),
            latched_71: self.state.latched_71.load(Ordering::Relaxed) != 0,
            redirect_mix: f32::from_bits(self.state.redirect_mix_bits.load(Ordering::Relaxed))
                .clamp(0.0, 1.0),
            sample_rate_hz: self.state.sample_rate_hz.load(Ordering::Relaxed),
            unlatch_remaining_ms: self.state.unlatch_remaining_ms.load(Ordering::Relaxed),
            last_block_frames: self.state.last_block_frames.load(Ordering::Relaxed),
            active_ch_mask: self.state.active_ch_mask.load(Ordering::Relaxed),
            upmix_status: UpmixStatus::from_u32(self.state.upmix_status.load(Ordering::Relaxed)),
            upmix_error: self.state.upmix_error.load(Ordering::Relaxed),
            active_instances: self.count_instances(),
            ..TelemetrySnapshot::default()
        };

        for ch in 0..NUM_CHANNELS {
            snap.in_peak[ch] = sanitize_meter(f32::from_bits(
                self.meters.in_peak_bits[ch].load(Ordering::Relaxed),
            ));
            snap.out_peak[ch] = sanitize_meter(f32::from_bits(
                self.meters.out_peak_bits[ch].load(Ordering::Relaxed),
            ));
            snap.in_rms[ch] = sanitize_meter(f32::from_bits(
                self.meters.in_rms_bits[ch].load(Ordering::Relaxed),
            ));
            snap.out_rms[ch] = sanitize_meter(f32::from_bits(
                self.meters.out_rms_bits[ch].load(Ordering::Relaxed),
            ));
        }

        // Pairs with the fence in `begin_telemetry_block`: if a value above came
        // from a newer block, this load sees the marker of that block.
        fence(Ordering::Acquire);
        snap.is_complete =
            self.state.block_started.load(Ordering::Relaxed) == snap.heartbeat as u32;
        snap
    }
}

#[inline]
fn sanitize_meter(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.min(4.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PersistedConfig;
    use crate::shm::{ShmClient, ShmHost};
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn layout_sizes_and_alignment() {
        assert_eq!(size_of::<ShmHeader>(), 64);
        assert_eq!(size_of::<ShmControl>(), 64);
        assert_eq!(size_of::<ShmTelemetryState>(), 64);
        assert_eq!(size_of::<ShmMeters>(), 128);
        assert_eq!(size_of::<SharedState>(), 320);
        assert_eq!(align_of::<SharedState>(), 64);
    }

    #[test]
    fn every_active_state_survives_shared_memory() {
        for state in [
            ActiveState::Idle,
            ActiveState::Stereo20,
            ActiveState::Auto51Redirect,
            ActiveState::Auto71Latched,
            ActiveState::Force71,
            ActiveState::Force51ToSide,
            ActiveState::Bypass,
            ActiveState::Auto51Native,
        ] {
            assert_eq!(ActiveState::from_u32(state as u32), state);
        }
    }

    #[test]
    fn pack_unpack_control_round_trip() {
        for mode in [
            ControlMode::Auto,
            ControlMode::Force71Native,
            ControlMode::Force51ToSide,
            ControlMode::Bypass,
        ] {
            for ms in [MIN_UNLATCH_MS, 1500, 2500, 5000, MAX_UNLATCH_MS] {
                for db in [MIN_THRESHOLD_DB_X10, -840, -720, -600, MAX_THRESHOLD_DB_X10] {
                    let w = pack_control(mode, ms, db, true, 123_456);
                    let u = unpack_control(w);
                    assert_eq!(u.mode, mode);
                    assert_eq!(u.unlatch_silence_ms, ms);
                    assert_eq!(u.threshold_db_x10, db);
                    assert_eq!(u.seq, 123_456);
                }
            }
        }
    }

    #[test]
    fn db_conversions_match_expected() {
        let lin_72 = db_x10_to_linear(-720);
        assert!((lin_72 - 2.5118864e-4).abs() < 1e-6);
        assert!((linear_to_db(0.5) - (-6.0206)).abs() < 0.05);
        assert_eq!(linear_to_db(0.0), -120.0);
    }

    #[test]
    fn shm_host_client_loopback_and_partial_update() {
        let name = format!("Local\\JA_XFi_Test_V2_{}", std::process::id());
        let cfg = PersistedConfig {
            mode: ControlMode::Auto,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
            stereo_upmix: false,
        };
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm host");
        let client = ShmClient::open_named_for_test(&name).expect("open test shm client");

        client
            .state()
            .apply_control(ControlMode::Force51ToSide, 5000, -600);
        // Partial update: change only threshold, preserving mode & timeout
        client.state().update_control(|c| ControlState {
            threshold_db_x10: -840,
            ..c
        });
        let snap = host.state().read_snapshot();
        assert_eq!(snap.mode, ControlMode::Force51ToSide);
        assert_eq!(snap.unlatch_silence_ms, 5000);
        assert_eq!(snap.threshold_db_x10, -840);
        assert_eq!(snap.active_instances, 1);

        // Second host opening same SHM preserves control values.
        let host2 = ShmHost::create_named_for_test(&name, &cfg).expect("reopen test shm host");
        let snap2 = host2.state().read_snapshot();
        assert_eq!(snap2.mode, ControlMode::Force51ToSide);
        assert_eq!(snap2.unlatch_silence_ms, 5000);
        assert_eq!(snap2.threshold_db_x10, -840);
        assert_eq!(snap2.active_instances, 2);

        drop(host2);
        assert_eq!(host.state().count_instances(), 1);
    }

    #[test]
    fn version_mismatch_rejected_by_client() {
        let name = format!("Local\\JA_XFi_Test_Ver_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm");
        host.state()
            .header
            .version
            .store(SHM_VERSION + 1, Ordering::Release);
        assert!(ShmClient::open_named_for_test(&name).is_none());
        // These values occupy the legacy v1 active_instances offset.
        for instances in [0, 1, 2, 3] {
            let header = &host.state().header;
            header.version.store(1, Ordering::Relaxed);
            header.init_state.store(instances, Ordering::Release);
            assert!(ShmHost::create_named_for_test(&name, &cfg).is_none());
            assert_eq!(header.version.load(Ordering::Relaxed), 1);
            assert_eq!(header.init_state.load(Ordering::Relaxed), instances);
        }
    }

    #[test]
    fn concurrent_two_host_init_single_initializer() {
        let name = Arc::new(format!("Local\\JA_XFi_Test_Conc_{}", std::process::id()));
        let cfg = PersistedConfig {
            mode: ControlMode::Force71Native,
            unlatch_silence_ms: 1500,
            threshold_db_x10: -600,
            stereo_upmix: false,
        };
        let n1 = Arc::clone(&name);
        let n2 = Arc::clone(&name);
        let h1 = thread::spawn(move || ShmHost::create_named_for_test(&n1, &cfg));
        let h2 = thread::spawn(move || ShmHost::create_named_for_test(&n2, &cfg));
        let a = h1.join().unwrap().expect("host1");
        let b = h2.join().unwrap().expect("host2");
        assert!(a.state().is_valid());
        assert!(b.state().is_valid());
        assert_eq!(a.state().load_control().mode, ControlMode::Force71Native);
        assert_eq!(a.state().count_instances(), 2);
    }

    #[test]
    fn a_killed_process_is_not_counted_and_its_slot_is_reused() {
        let name = format!("Local\\JA_XFi_Test_Slots_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let first = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let slots = &first.state().header.instance_pids;
        // What a killed process leaves behind. Windows only hands out PIDs that
        // are multiples of four, so this one never belongs to a process.
        let dead_pid = u32::MAX;
        slots[1].store(dead_pid, Ordering::Relaxed);
        assert_eq!(first.state().read_snapshot().active_instances, 1);

        let others: Vec<_> = (1..MAX_COUNTED_INSTANCES)
            .map(|_| ShmHost::create_named_for_test(&name, &cfg).unwrap())
            .collect();
        assert!(slots
            .iter()
            .all(|slot| slot.load(Ordering::Relaxed) != dead_pid));
        assert_eq!(
            first.state().count_instances(),
            MAX_COUNTED_INSTANCES as u32
        );

        // A full table must neither stop an instance nor lose someone else's slot.
        let uncounted = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        drop(uncounted);
        assert_eq!(
            first.state().count_instances(),
            MAX_COUNTED_INSTANCES as u32
        );
        drop(others);
        assert_eq!(first.state().count_instances(), 1);
    }

    #[test]
    fn complete_snapshots_never_mix_two_blocks() {
        let name = format!("Local\\JA_XFi_Test_Torn_{}", std::process::id());
        let host = ShmHost::create_named_for_test(&name, &PersistedConfig::default()).unwrap();
        let client = ShmClient::open_named_for_test(&name).unwrap();
        let stop = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let writer_stop = Arc::clone(&stop);
        let writer = thread::spawn(move || {
            let state = host.state();
            let mut value = 0u32;
            while !writer_stop.load(Ordering::Relaxed) {
                value = (value + 1) % 1000;
                let block = state.begin_telemetry_block();
                let bits = (value as f32 / 1000.0).to_bits();
                let meters = &state.meters;
                for bank in [
                    &meters.in_peak_bits,
                    &meters.out_peak_bits,
                    &meters.in_rms_bits,
                    &meters.out_rms_bits,
                ] {
                    bank.iter().for_each(|m| m.store(bits, Ordering::Relaxed));
                }
                state
                    .state
                    .last_block_frames
                    .store(value, Ordering::Relaxed);
                block.finish();
                // About as long as the plugin needs for the rest of a tiny block.
                (0..200).for_each(|_| core::hint::spin_loop());
            }
            host
        });
        let mut blocks = std::collections::HashSet::new();
        for _ in 0..200_000 {
            let snap = client.state().read_snapshot();
            if !snap.is_complete {
                continue;
            }
            let expected = snap.last_block_frames as f32 / 1000.0;
            let meters = [snap.in_peak, snap.out_peak, snap.in_rms, snap.out_rms];
            assert!(meters.iter().flatten().all(|v| *v == expected), "{snap:?}");
            blocks.insert(snap.last_block_frames);
        }
        stop.store(true, Ordering::Relaxed);
        drop(writer.join().unwrap());
        assert!(
            blocks.len() > 100,
            "the writer hardly ran: {}",
            blocks.len()
        );
    }

    #[test]
    fn a_publisher_stopped_inside_a_block_is_reported() {
        let name = format!("Local\\JA_XFi_Test_Stopped_{}", std::process::id());
        let host = ShmHost::create_named_for_test(&name, &PersistedConfig::default()).unwrap();
        host.state().begin_telemetry_block().finish();
        let _ = host.state().begin_telemetry_block();
        let stopped = host.state().read_snapshot();
        assert_eq!((stopped.heartbeat, stopped.is_complete), (1, false));
        // The next owner continues with the same number and ends the mismatch.
        host.state().begin_telemetry_block().finish();
        let resumed = host.state().read_snapshot();
        assert_eq!((resumed.heartbeat, resumed.is_complete), (2, true));
    }

    #[test]
    fn telemetry_publisher_is_owned_by_one_instance_and_hands_off_on_close() {
        let name = format!("Local\\JA_XFi_Test_Publisher_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let first = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let second = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let third = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        assert!(first.can_publish_telemetry());
        assert!(!second.can_publish_telemetry());
        drop(third);
        assert!(first.can_publish_telemetry());
        drop(first);
        assert!(second.can_publish_telemetry());
        assert_eq!(second.state().read_snapshot().active_instances, 1);
    }

    #[test]
    fn telemetry_moves_to_a_running_instance_when_the_owner_stops_beating() {
        const BLOCK_SECS: f32 = 0.01;
        let name = format!("Local\\JA_XFi_Test_Stall_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let mut owner = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let mut second = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let mut third = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let beat = |host: &ShmHost| {
            host.state().state.heartbeat.fetch_add(1, Ordering::Release);
        };

        // A beating owner keeps telemetry however long the others run.
        for _ in 0..500 {
            assert!(owner.claim_telemetry(BLOCK_SECS));
            beat(&owner);
            assert!(!second.claim_telemetry(BLOCK_SECS));
        }

        // The owner's process is still alive here. That is also how a reused
        // PID looks, so only the missing heartbeat may decide.
        let blocks = (1..=60).find(|_| second.claim_telemetry(BLOCK_SECS));
        assert!(
            matches!(blocks, Some(20..=30)),
            "took over after {blocks:?}"
        );

        // The former owner and a late waiter both leave the new owner alone.
        for _ in 0..500 {
            beat(&second);
            assert!(second.claim_telemetry(BLOCK_SECS));
            assert!(!owner.claim_telemetry(BLOCK_SECS));
            assert!(!third.claim_telemetry(BLOCK_SECS));
        }
    }

    #[test]
    fn waiting_instances_do_not_steal_from_an_owner_that_just_took_over() {
        let name = format!("Local\\JA_XFi_Test_Waiters_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let _stopped = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let mut second = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        let mut third = ShmHost::create_named_for_test(&name, &cfg).unwrap();
        // Both have waited long enough; the winner has not published a block yet.
        for _ in 0..24 {
            assert!(!second.claim_telemetry(0.01));
            assert!(!third.claim_telemetry(0.01));
        }
        assert!((0..4).any(|_| second.claim_telemetry(0.01)));
        for _ in 0..10 {
            assert!(!third.claim_telemetry(0.01));
        }
        assert!(second.can_publish_telemetry());
    }
}
