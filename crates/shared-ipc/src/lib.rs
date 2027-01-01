use core::mem::{align_of, size_of};
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};

pub mod config;
pub mod shm;

pub const SHM_NAME_GLOBAL: &str = "Global\\JA_XFi_Smart_51_71_SHM";
pub const SHM_NAME_LOCAL: &str = "Local\\JA_XFi_Smart_51_71_SHM";

pub const SHM_MAGIC: u32 = 0x5846_3537; // "XF57"
pub const SHM_VERSION: u32 = 1;
pub const NUM_CHANNELS: usize = 8;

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

    pub fn label_vi(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Thông minh)",
            Self::Force71Native => "Force 7.1 Native",
            Self::Force51ToSide => "Force 5.1 → Side",
            Self::Bypass => "Bypass (Tắt tạm)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Force71Native => "7.1 Native",
            Self::Force51ToSide => "5.1 → Side",
            Self::Bypass => "Bypass",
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
            _ => Self::Idle,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle / Standby",
            Self::Stereo20 => "Auto • 2.0 Stereo",
            Self::Auto51Redirect => "Auto • 5.1 → Side",
            Self::Auto71Latched => "Auto • 7.1 Latched",
            Self::Force71 => "Force 7.1 Native",
            Self::Force51ToSide => "Force 5.1 → Side",
            Self::Bypass => "Bypass",
        }
    }
}

#[repr(C, align(64))]
pub struct ShmHeader {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    pub struct_size: AtomicU32,
    pub active_instances: AtomicU32,
    pub host_pid: AtomicU32,
    pub flags: AtomicU32,
    pub _pad: [u32; 10],
}

#[repr(C, align(64))]
pub struct ShmControl {
    pub control_seq: AtomicU32,
    pub mode: AtomicU32,
    pub unlatch_silence_ms: AtomicU32,
    pub threshold_linear_bits: AtomicU32,
    pub threshold_db_x10: AtomicI32,
    pub _pad: [u32; 11],
}

#[repr(C, align(64))]
pub struct ShmTelemetryState {
    pub heartbeat: AtomicU64,
    pub total_frames: AtomicU64,
    pub active_state: AtomicU32,
    pub latched_71: AtomicU32,
    pub redirect_mix_bits: AtomicU32,
    pub sample_rate_hz: AtomicU32,
    pub unlatch_remaining_ms: AtomicU32,
    pub last_block_frames: AtomicU32,
    pub active_ch_mask: AtomicU32,
    pub _pad: [u32; 5],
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
    pub host_pid: u32,
    pub active_instances: u32,
    pub mode: ControlMode,
    pub unlatch_silence_ms: u32,
    pub threshold_db_x10: i32,
    pub heartbeat: u64,
    pub total_frames: u64,
    pub active_state: ActiveState,
    pub latched_71: bool,
    pub redirect_mix: f32,
    pub sample_rate_hz: u32,
    pub unlatch_remaining_ms: u32,
    pub last_block_frames: u32,
    pub active_ch_mask: u32,
    pub in_peak: [f32; NUM_CHANNELS],
    pub out_peak: [f32; NUM_CHANNELS],
    pub in_rms: [f32; NUM_CHANNELS],
    pub out_rms: [f32; NUM_CHANNELS],
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            host_pid: 0,
            active_instances: 0,
            mode: ControlMode::Auto,
            unlatch_silence_ms: DEFAULT_UNLATCH_MS,
            threshold_db_x10: DEFAULT_THRESHOLD_DB_X10,
            heartbeat: 0,
            total_frames: 0,
            active_state: ActiveState::Idle,
            latched_71: false,
            redirect_mix: 1.0,
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            unlatch_remaining_ms: 0,
            last_block_frames: 0,
            active_ch_mask: 0,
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

impl SharedState {
    /// Initializes header, control, and telemetry only if the shared block has not
    /// been initialized with the current magic/version/size yet.
    pub fn init_if_needed(&self, cfg: &config::PersistedConfig, host_pid: u32) {
        let existing_magic = self.header.magic.load(Ordering::Acquire);
        let existing_version = self.header.version.load(Ordering::Acquire);
        let existing_size = self.header.struct_size.load(Ordering::Acquire);
        if existing_magic == SHM_MAGIC
            && existing_version == SHM_VERSION
            && existing_size == size_of::<SharedState>() as u32
        {
            self.header.host_pid.store(host_pid, Ordering::Relaxed);
            return;
        }

        let unlatch_ms = clamp_unlatch_ms(cfg.unlatch_silence_ms);
        let thresh_db_x10 = clamp_threshold_db_x10(cfg.threshold_db_x10);
        let thresh_lin = db_x10_to_linear(thresh_db_x10);

        self.control.mode.store(cfg.mode as u32, Ordering::Relaxed);
        self.control
            .unlatch_silence_ms
            .store(unlatch_ms, Ordering::Relaxed);
        self.control
            .threshold_db_x10
            .store(thresh_db_x10, Ordering::Relaxed);
        self.control
            .threshold_linear_bits
            .store(thresh_lin.to_bits(), Ordering::Relaxed);
        self.control.control_seq.store(1, Ordering::Release);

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

        for ch in 0..NUM_CHANNELS {
            self.meters.in_peak_bits[ch].store(0, Ordering::Relaxed);
            self.meters.out_peak_bits[ch].store(0, Ordering::Relaxed);
            self.meters.in_rms_bits[ch].store(0, Ordering::Relaxed);
            self.meters.out_rms_bits[ch].store(0, Ordering::Relaxed);
        }

        self.header.active_instances.store(0, Ordering::Relaxed);
        self.header.host_pid.store(host_pid, Ordering::Relaxed);
        self.header.flags.store(0, Ordering::Relaxed);
        self.header.version.store(SHM_VERSION, Ordering::Relaxed);
        self.header
            .struct_size
            .store(size_of::<SharedState>() as u32, Ordering::Relaxed);
        // Publish magic last with Release ordering so clients validate fully initialized memory.
        self.header.magic.store(SHM_MAGIC, Ordering::Release);
    }

    pub fn is_valid(&self) -> bool {
        self.header.magic.load(Ordering::Acquire) == SHM_MAGIC
            && self.header.version.load(Ordering::Acquire) == SHM_VERSION
            && self.header.struct_size.load(Ordering::Acquire) == size_of::<SharedState>() as u32
    }

    pub fn apply_control(&self, mode: ControlMode, unlatch_silence_ms: u32, threshold_db_x10: i32) {
        let clamped_ms = clamp_unlatch_ms(unlatch_silence_ms);
        let clamped_db = clamp_threshold_db_x10(threshold_db_x10);
        let lin = db_x10_to_linear(clamped_db);

        self.control.mode.store(mode as u32, Ordering::Relaxed);
        self.control
            .unlatch_silence_ms
            .store(clamped_ms, Ordering::Relaxed);
        self.control
            .threshold_db_x10
            .store(clamped_db, Ordering::Relaxed);
        self.control
            .threshold_linear_bits
            .store(lin.to_bits(), Ordering::Relaxed);
        self.control.control_seq.fetch_add(1, Ordering::Release);
    }

    pub fn read_snapshot(&self) -> TelemetrySnapshot {
        let mut snap = TelemetrySnapshot {
            host_pid: self.header.host_pid.load(Ordering::Relaxed),
            active_instances: self.header.active_instances.load(Ordering::Relaxed),
            mode: ControlMode::from_u32(self.control.mode.load(Ordering::Relaxed)),
            unlatch_silence_ms: clamp_unlatch_ms(
                self.control.unlatch_silence_ms.load(Ordering::Relaxed),
            ),
            threshold_db_x10: clamp_threshold_db_x10(
                self.control.threshold_db_x10.load(Ordering::Relaxed),
            ),
            heartbeat: self.state.heartbeat.load(Ordering::Acquire),
            total_frames: self.state.total_frames.load(Ordering::Relaxed),
            active_state: ActiveState::from_u32(self.state.active_state.load(Ordering::Relaxed)),
            latched_71: self.state.latched_71.load(Ordering::Relaxed) != 0,
            redirect_mix: f32::from_bits(self.state.redirect_mix_bits.load(Ordering::Relaxed))
                .clamp(0.0, 1.0),
            sample_rate_hz: self.state.sample_rate_hz.load(Ordering::Relaxed),
            unlatch_remaining_ms: self.state.unlatch_remaining_ms.load(Ordering::Relaxed),
            last_block_frames: self.state.last_block_frames.load(Ordering::Relaxed),
            active_ch_mask: self.state.active_ch_mask.load(Ordering::Relaxed),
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
    fn db_conversions_match_expected() {
        let lin_72 = db_x10_to_linear(-720);
        assert!((lin_72 - 2.5118864e-4).abs() < 1e-6);
        assert!((linear_to_db(0.5) - (-6.0206)).abs() < 0.05);
        assert_eq!(linear_to_db(0.0), -120.0);
    }

    #[test]
    fn shm_host_client_loopback_preserves_control() {
        let name = format!("Local\\JA_XFi_Test_{}", std::process::id());
        let cfg = PersistedConfig {
            mode: ControlMode::Auto,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
        };
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm host");
        let client = ShmClient::open_named_for_test(&name).expect("open test shm client");

        client.state().apply_control(ControlMode::Force51ToSide, 5000, -600);
        let snap = host.state().read_snapshot();
        assert_eq!(snap.mode, ControlMode::Force51ToSide);
        assert_eq!(snap.unlatch_silence_ms, 5000);
        assert_eq!(snap.threshold_db_x10, -600);
        assert_eq!(snap.active_instances, 1);

        // Second host opening same SHM must preserve control values.
        let host2 = ShmHost::create_named_for_test(&name, &cfg).expect("reopen test shm host");
        let snap2 = host2.state().read_snapshot();
        assert_eq!(snap2.mode, ControlMode::Force51ToSide);
        assert_eq!(snap2.unlatch_silence_ms, 5000);
        assert_eq!(snap2.active_instances, 2);

        drop(host2);
        assert_eq!(host.state().header.active_instances.load(Ordering::Relaxed), 1);
    }
}
