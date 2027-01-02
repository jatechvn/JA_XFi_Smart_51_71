use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::Ordering;

mod cmss;
mod com;
mod endpoint;
mod limiter;
mod stereo_upmix;
mod upmix_loader;

use stereo_upmix::{StereoUpmix, MAX_BLOCK};
use upmix_loader::UpmixLoader;
use xfi_shared_ipc::config::PersistedConfig;
use xfi_shared_ipc::shm::ShmHost;
use xfi_shared_ipc::{
    clamp_unlatch_ms, db_x10_to_linear, unpack_control, ActiveState, ControlMode,
    DEFAULT_SAMPLE_RATE_HZ, NUM_CHANNELS,
};

const VST_MAGIC: i32 = 0x5673_7450; // 'VstP'
const EFF_FLAGS_CAN_REPLACING: i32 = 1 << 4;
const PLUG_CATEG_EFFECT: isize = 1;

// VST 2.4 opcodes
const EFF_OPEN: i32 = 0;
const EFF_CLOSE: i32 = 1;
const EFF_SET_SAMPLE_RATE: i32 = 10;
const EFF_SET_BLOCK_SIZE: i32 = 11;
const EFF_MAINS_CHANGED: i32 = 12;
const EFF_GET_PLUG_CATEGORY: i32 = 35;
const EFF_GET_EFFECT_NAME: i32 = 45;
const EFF_GET_VENDOR_STRING: i32 = 47;
const EFF_GET_PRODUCT_STRING: i32 = 48;
const EFF_GET_VENDOR_VERSION: i32 = 49;
const EFF_GET_VST_VERSION: i32 = 58;
const EFF_START_PROCESS: i32 = 71;
const EFF_STOP_PROCESS: i32 = 72;

// Routing & detector parameters
const FADE_SECS: f32 = 0.020;
const SIDE_ATTACK_SECS: f32 = 0.010;
const SIDE_DC_HPF_HZ: f32 = 20.0;
const SIDE_HIT_INC: u32 = 3;
const SIDE_MISS_DEC: u32 = 1;
// A DC step or pulse makes at most two swings (up, down); a tone keeps swinging.
const SIDE_MIN_SWINGS: u32 = 3;
// Merges the filter ringing around one DC edge into a single swing.
const SIDE_SWING_GAP_SECS: f32 = 0.003;
// Longer than a half cycle of the lowest audible tone (16 Hz = 31 ms).
const SIDE_SWING_EXPIRY_SECS: f32 = 0.040;
// Ends a 7.1 latch left over from earlier audio, for example after switching a film from
// its 7.1 to its 5.1 track. The silence and stereo timeouts never run out while a 5.1
// film keeps playing. Counts only time in which the rear is heard and the sides are not.
// 84 minutes sampled from four real 7.1 films never had more than 1.8 s of it.
const REAR_ONLY_UNLATCH_SECS: f64 = 8.0;
// The popup shows only this last part of it. Short pauses of the sides are normal in 7.1
// and must not make a countdown flash.
const REAR_ONLY_COUNTDOWN_SECS: f64 = 4.0;
// Names a latched source 7.1 once rear and sides have been heard together this long.
const REAR_CONFIRM_SECS: f64 = 0.010;
// Names it 5.1 again after this much side audio without the rear. Long, because real 7.1
// films have such passages (26 s in one of them) and a late name does no harm.
const REAR_ABSENT_SECS: f64 = 60.0;
// Far less is enough while the rear is exactly 0, as it always is when a 5.1 source has no
// such channel. In a 7.1 film a pausing rear nearly always keeps some noise, which a player
// that rounds to 16 bit turned into 0 for up to 3.2 s. Digital silence does occur (34 s in
// the opening of one film); the name then returns with the first rear sound.
const REAR_EMPTY_SECS: f64 = 5.0;
const HEADROOM_KNEE: f32 = 0.95;
const HEADROOM_RANGE: f32 = 1.0 - HEADROOM_KNEE; // 0.05
const PEAK_RELEASE_SECS: f32 = 0.080;
const DEFAULT_SAMPLE_RATE: f32 = DEFAULT_SAMPLE_RATE_HZ as f32;
const PLUGIN_VERSION: i32 = 1300;

// Channel indices (Windows WAVEFORMATEXTENSIBLE / Equalizer APO order)
const CH_L: usize = 0;
const CH_R: usize = 1;
const CH_C: usize = 2;
const CH_LFE: usize = 3;
const CH_RL: usize = 4;
const CH_RR: usize = 5;
const CH_SL: usize = 6;
const CH_SR: usize = 7;

type AudioMasterCallback = Option<
    extern "C" fn(
        effect: *mut AEffect,
        opcode: i32,
        index: i32,
        value: isize,
        ptr: *mut c_void,
        opt: f32,
    ) -> isize,
>;

type DispatcherProc = Option<
    extern "C" fn(
        effect: *mut AEffect,
        opcode: i32,
        index: i32,
        value: isize,
        ptr: *mut c_void,
        opt: f32,
    ) -> isize,
>;

type ProcessProc = Option<
    extern "C" fn(
        effect: *mut AEffect,
        inputs: *const *const f32,
        outputs: *const *mut f32,
        sample_frames: i32,
    ),
>;

type ProcessDoubleProc = Option<
    extern "C" fn(
        effect: *mut AEffect,
        inputs: *const *const f64,
        outputs: *const *mut f64,
        sample_frames: i32,
    ),
>;

type SetParameterProc = Option<extern "C" fn(effect: *mut AEffect, index: i32, parameter: f32)>;
type GetParameterProc = Option<extern "C" fn(effect: *mut AEffect, index: i32) -> f32>;

#[repr(C)]
pub struct AEffect {
    pub magic: i32,
    pub dispatcher: DispatcherProc,
    pub process: ProcessProc,
    pub set_parameter: SetParameterProc,
    pub get_parameter: GetParameterProc,
    pub num_programs: i32,
    pub num_params: i32,
    pub num_inputs: i32,
    pub num_outputs: i32,
    pub flags: i32,
    pub resvd1: isize,
    pub resvd2: isize,
    pub initial_delay: i32,
    pub real_qualities: i32,
    pub off_qualities: i32,
    pub io_ratio: f32,
    pub object: *mut c_void,
    pub user: *mut c_void,
    pub unique_id: i32,
    pub version: i32,
    pub process_replacing: ProcessProc,
    pub process_double_replacing: ProcessDoubleProc,
    pub future: [u8; 56],
}

const _: () = assert!(size_of::<AEffect>() == 192);

/// Blend into the soft knee as the second contribution increases. At a
/// zero crossing (or the end of the fade) the single source stays at unity.
/// The knee ends at full scale, or at the louder source if that is already
/// above it: a fixed end would cut such a source as soon as the other one
/// leaves zero, which is an audible step.
#[inline]
fn mix_side(side: f32, rear: f32) -> f32 {
    if rear == 0.0 {
        return side;
    }
    if side == 0.0 {
        return rear;
    }
    let sum = side + rear;
    let magnitude = sum.abs();
    let ceiling = side.abs().max(rear.abs()).max(1.0);
    let knee = HEADROOM_KNEE * ceiling;
    if magnitude <= knee {
        return sum;
    }
    let range = HEADROOM_RANGE * ceiling;
    let excess = magnitude - knee;
    let shaped = knee + range * (excess / (excess + range));
    let overlap = (side.abs().min(rear.abs()) / range).min(1.0);
    let bounded = magnitude.min(ceiling);
    (bounded + (shaped.min(ceiling) - bounded) * overlap).copysign(sum)
}

/// Sidechain detector of one side channel. The audio path never reads it.
#[derive(Clone, Copy, Default)]
struct SideDetector {
    // 1-pole low-pass at SIDE_DC_HPF_HZ; subtracting it gives the AC part.
    dc_low_pass: f32,
    // Largest or smallest sample since the last change of direction.
    extreme: f32,
    rising: bool,
    swings: u32,
    samples_since_swing: u32,
}

impl SideDetector {
    /// Returns whether the channel carries more than DC at this sample.
    #[inline]
    fn step(&mut self, sample: f32, threshold: f32, timing: &SideTiming) -> bool {
        let low_pass = self.dc_low_pass + timing.dc_alpha * (sample - self.dc_low_pass);
        // One NaN or Inf would stay in the filter and block Auto for good.
        if !low_pass.is_finite() {
            return false;
        }
        self.dc_low_pass = low_pass;
        self.track_swing(sample, threshold, timing);
        // The raw gate prevents latching on the high-pass tail of a DC step.
        sample.abs() > threshold && (sample - low_pass).abs() > threshold
    }

    /// Counts direction changes larger than the +/-threshold band. Noise that
    /// stays inside the band cannot make one, so a DC level plus dither never
    /// looks like a signal; any tone loud enough for the gate in `step` does.
    #[inline]
    fn track_swing(&mut self, sample: f32, threshold: f32, timing: &SideTiming) {
        self.samples_since_swing = self.samples_since_swing.saturating_add(1);
        if self.samples_since_swing > timing.swing_expiry {
            self.swings = 0;
        }
        let reversal = if self.rising {
            self.extreme - sample
        } else {
            sample - self.extreme
        };
        if reversal > 2.0 * threshold {
            self.rising = !self.rising;
            self.extreme = sample;
            if self.swings == 0 || self.samples_since_swing >= timing.swing_gap {
                self.swings = self.swings.saturating_add(1);
                self.samples_since_swing = 0;
            }
        } else if reversal < 0.0 {
            self.extreme = sample;
        }
    }
}

/// Sample-rate dependent constants shared by both side detectors.
#[derive(Clone, Copy, Default)]
struct SideTiming {
    dc_alpha: f32,
    swing_gap: u32,
    swing_expiry: u32,
}

/// Tells 7.1 from a 5.1 source that already plays on the sides. This only names the source
/// for the Tray: both pass through unchanged.
#[derive(Clone, Copy, Default)]
struct RearPresence {
    heard_secs: f64,
    absent_secs: f64,
    empty_secs: f64,
    is_confirmed: bool,
}

impl RearPresence {
    #[inline]
    fn step(&mut self, side_active: bool, rear_peak: f32, threshold: f32, dt_secs: f64) {
        if rear_peak > 0.0 {
            self.empty_secs = 0.0;
        } else if side_active {
            self.empty_secs += dt_secs;
        }
        match (side_active, rear_peak > threshold) {
            (true, true) => {
                self.absent_secs = 0.0;
                self.heard_secs += dt_secs;
                self.is_confirmed |= self.heard_secs >= REAR_CONFIRM_SECS;
            }
            (true, false) => {
                self.absent_secs += dt_secs;
                if self.absent_secs >= REAR_ABSENT_SECS || self.empty_secs >= REAR_EMPTY_SECS {
                    *self = Self::default();
                }
            }
            // Without the sides this can be a 5.1 film after a 7.1 one, so it confirms nothing.
            (false, true) => self.absent_secs = 0.0,
            // Dialogue alone says nothing about the layout.
            (false, false) => {}
        }
    }
}

struct SmartRouterState {
    sample_rate: f32,
    dt_secs: f64,
    unlatch_ms: u32,
    threshold: f32,
    mode: ControlMode,
    silence_limit_secs: f64,
    silence_secs: f64,
    stereo_unlatch_limit_secs: f64,
    stereo_only_secs: f64,
    rear_only_secs: f64,
    side_attack_limit: u32,
    side_attack_score: u32,
    side_timing: SideTiming,
    side_detectors: [SideDetector; 2],
    fade_step: f32,
    redirect_mix: f32, // 1.0 = redirect RL/RR -> SL/SR, 0.0 = native 7.1 passthrough
    latched_71: bool,
    rear_presence: RearPresence,
    last_control_raw: u64,
    is_upmix_wanted: bool,
    upmix: StereoUpmix,
    meter_in_peak: [f32; NUM_CHANNELS],
    meter_out_peak: [f32; NUM_CHANNELS],
    shm: Option<ShmHost>,
}

impl SmartRouterState {
    fn new(
        sample_rate: f32,
        cfg: PersistedConfig,
        shm: Option<ShmHost>,
        upmix_loader: UpmixLoader,
    ) -> Self {
        let mut s = Self {
            sample_rate: DEFAULT_SAMPLE_RATE,
            dt_secs: 1.0 / (DEFAULT_SAMPLE_RATE as f64),
            unlatch_ms: clamp_unlatch_ms(cfg.unlatch_silence_ms),
            threshold: db_x10_to_linear(cfg.threshold_db_x10),
            mode: cfg.mode,
            silence_limit_secs: 2.5,
            silence_secs: 0.0,
            stereo_unlatch_limit_secs: 5.0,
            stereo_only_secs: 0.0,
            rear_only_secs: 0.0,
            side_attack_limit: 1,
            side_attack_score: 0,
            side_timing: SideTiming::default(),
            side_detectors: [SideDetector::default(); 2],
            fade_step: 1.0,
            redirect_mix: if matches!(cfg.mode, ControlMode::Force71Native | ControlMode::Bypass) {
                0.0
            } else {
                1.0
            },
            latched_71: false,
            rear_presence: RearPresence::default(),
            last_control_raw: 0,
            is_upmix_wanted: cfg.stereo_upmix,
            upmix: StereoUpmix::new(upmix_loader, DEFAULT_SAMPLE_RATE),
            meter_in_peak: [0.0; NUM_CHANNELS],
            meter_out_peak: [0.0; NUM_CHANNELS],
            shm,
        };
        s.set_sample_rate(sample_rate);
        s.sync_control_from_shm();
        s
    }

    #[cfg(test)]
    fn new_standalone(sample_rate: f32) -> Self {
        Self::new(
            sample_rate,
            PersistedConfig {
                mode: ControlMode::Auto,
                unlatch_silence_ms: xfi_shared_ipc::DEFAULT_UNLATCH_MS,
                threshold_db_x10: xfi_shared_ipc::DEFAULT_THRESHOLD_DB_X10,
                stereo_upmix: false,
            },
            None,
            UpmixLoader::idle(),
        )
    }

    #[inline]
    fn recompute_timings(&mut self) {
        self.dt_secs = 1.0 / (self.sample_rate as f64);
        self.silence_limit_secs = (self.unlatch_ms as f64) / 1000.0;
        let stereo_ms = self.unlatch_ms.saturating_mul(2).max(5_000);
        self.stereo_unlatch_limit_secs = (stereo_ms as f64) / 1000.0;
        // Asymmetric +3 / -1 leaky counter: 10 ms continuous tone = 10 ms * sr * 3
        self.side_attack_limit =
            ((self.sample_rate * SIDE_ATTACK_SECS).round().max(1.0) as u32) * SIDE_HIT_INC;
        self.side_timing = SideTiming {
            dc_alpha: (core::f32::consts::TAU * SIDE_DC_HPF_HZ / self.sample_rate)
                .clamp(1.0e-5, 0.25),
            swing_gap: (self.sample_rate * SIDE_SWING_GAP_SECS).round() as u32,
            swing_expiry: (self.sample_rate * SIDE_SWING_EXPIRY_SECS).round() as u32,
        };
        self.fade_step = 1.0 / (self.sample_rate * FADE_SECS).max(1.0);
    }

    #[inline]
    fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = if sr.is_finite() {
            sr.clamp(8_000.0, 384_000.0)
        } else {
            DEFAULT_SAMPLE_RATE
        };
        self.upmix.set_sample_rate(self.sample_rate);
        // Preserve the accumulated unlatch counters across sample-rate changes!
        self.recompute_timings();
    }

    #[inline]
    fn reset_detectors(&mut self) {
        self.latched_71 = false;
        self.rear_presence = RearPresence::default();
        self.silence_secs = 0.0;
        self.stereo_only_secs = 0.0;
        self.rear_only_secs = 0.0;
        self.side_attack_score = 0;
        self.side_detectors = [SideDetector::default(); 2];
    }

    #[inline]
    fn reset(&mut self) {
        self.reset_detectors();
        self.upmix.reset();
        self.redirect_mix = match self.mode {
            ControlMode::Force71Native | ControlMode::Bypass => 0.0,
            ControlMode::Auto | ControlMode::Force51ToSide => 1.0,
        };
        self.meter_in_peak = [0.0; NUM_CHANNELS];
        self.meter_out_peak = [0.0; NUM_CHANNELS];
    }

    /// Reads the entire control state in ONE atomic 64-bit Acquire load (lock-free, zero torn reads).
    #[inline]
    fn sync_control_from_shm(&mut self) {
        let Some(shm) = self.shm.as_ref() else {
            return;
        };
        let raw = shm.state().load_control_raw();
        if raw == self.last_control_raw {
            return;
        }
        self.last_control_raw = raw;

        let ctrl = unpack_control(raw);
        if ctrl.mode != self.mode {
            self.mode = ctrl.mode;
            self.reset_detectors();
        }
        self.unlatch_ms = ctrl.unlatch_silence_ms;
        self.threshold = db_x10_to_linear(ctrl.threshold_db_x10);
        self.is_upmix_wanted = ctrl.stereo_upmix;
        self.recompute_timings();
    }

    /// # Safety
    /// Every pointer must be valid for reading `frames` samples.
    #[inline]
    unsafe fn prepare_upmix(
        &mut self,
        inputs: &[*const f32; NUM_CHANNELS],
        start: usize,
        frames: usize,
    ) {
        let len = MAX_BLOCK.min(frames - start);
        let block = inputs.map(|channel| core::slice::from_raw_parts(channel.add(start), len));
        let is_allowed = self.mode == ControlMode::Auto;
        self.upmix
            .prepare(&block, self.threshold, is_allowed, self.is_upmix_wanted);
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn step_sample(
        &mut self,
        l: f32,
        r: f32,
        c: f32,
        lfe: f32,
        rl: f32,
        rr: f32,
        sl: f32,
        sr: f32,
    ) -> (f32, f32, f32, f32) {
        let threshold = self.threshold;
        let target_mix = match self.mode {
            ControlMode::Auto => {
                let mut side_active = false;
                let mut side_swinging = false;
                for (detector, sample) in self.side_detectors.iter_mut().zip([sl, sr]) {
                    side_active |= detector.step(sample, threshold, &self.side_timing);
                    side_swinging |= detector.swings >= SIDE_MIN_SWINGS;
                }
                let rear_active = rl.abs() > threshold || rr.abs() > threshold;
                if self.latched_71 {
                    let rear_peak = rl.abs().max(rr.abs());
                    self.rear_presence
                        .step(side_active, rear_peak, threshold, self.dt_secs);
                }

                if side_active {
                    if !self.latched_71 {
                        // Capped, so a DC step that never latches is forgotten
                        // within three attack times.
                        self.side_attack_score =
                            (self.side_attack_score + SIDE_HIT_INC).min(self.side_attack_limit);
                        if side_swinging && self.side_attack_score >= self.side_attack_limit {
                            self.latched_71 = true;
                            self.silence_secs = 0.0;
                            self.stereo_only_secs = 0.0;
                        }
                    } else {
                        self.silence_secs = 0.0;
                        self.stereo_only_secs = 0.0;
                        self.rear_only_secs = 0.0;
                    }
                } else if !self.latched_71 {
                    self.side_attack_score = self.side_attack_score.saturating_sub(SIDE_MISS_DEC);
                } else {
                    let multichannel_active =
                        rear_active || c.abs() > threshold || lfe.abs() > threshold;
                    let front_lr_active = l.abs() > threshold || r.abs() > threshold;

                    if multichannel_active {
                        self.silence_secs = 0.0;
                        self.stereo_only_secs = 0.0;
                        // Dialogue alone says nothing about the layout, so it neither
                        // counts nor restarts the count.
                        if rear_active {
                            self.rear_only_secs += self.dt_secs;
                            if self.rear_only_secs >= REAR_ONLY_UNLATCH_SECS {
                                self.reset_detectors();
                            }
                        }
                    } else if front_lr_active {
                        self.silence_secs = 0.0;
                        self.stereo_only_secs += self.dt_secs;
                        if self.stereo_only_secs >= self.stereo_unlatch_limit_secs {
                            self.reset_detectors();
                        }
                    } else {
                        self.silence_secs += self.dt_secs;
                        self.stereo_only_secs += self.dt_secs;
                        if self.silence_secs >= self.silence_limit_secs
                            || self.stereo_only_secs >= self.stereo_unlatch_limit_secs
                        {
                            self.reset_detectors();
                        }
                    }
                }

                if self.latched_71 {
                    0.0
                } else {
                    1.0
                }
            }
            ControlMode::Force71Native | ControlMode::Bypass => {
                self.reset_detectors();
                0.0
            }
            ControlMode::Force51ToSide => {
                self.reset_detectors();
                1.0
            }
        };

        if self.redirect_mix < target_mix {
            self.redirect_mix = (self.redirect_mix + self.fade_step).min(target_mix);
        } else if self.redirect_mix > target_mix {
            self.redirect_mix = (self.redirect_mix - self.fade_step).max(target_mix);
        }

        let mix = self.redirect_mix;
        if mix <= 0.0 {
            // Bit-exact passthrough (preserves signed zero -0.0f)
            (rl, rr, sl, sr)
        } else if rl == 0.0 && rr == 0.0 {
            // Pure stereo / side-only bit-exact passthrough (preserves signed zero -0.0f)
            (rl, rr, sl, sr)
        } else if mix >= 1.0 {
            (0.0, 0.0, mix_side(sl, rl), mix_side(sr, rr))
        } else {
            let keep = 1.0 - mix;
            (
                rl * keep,
                rr * keep,
                mix_side(sl, rl * mix),
                mix_side(sr, rr * mix),
            )
        }
    }

    #[inline]
    fn claim_telemetry(&mut self, frames: usize) -> bool {
        let block_secs = frames as f32 / self.sample_rate;
        self.shm
            .as_mut()
            .is_some_and(|shm| shm.claim_telemetry(block_secs))
    }

    #[inline]
    fn remaining_unlatch_ms(&self) -> u32 {
        if self.mode != ControlMode::Auto || !self.latched_71 {
            return 0;
        }
        let rem_secs = if self.silence_secs > 0.0 {
            let rem_sil = (self.silence_limit_secs - self.silence_secs).max(0.0);
            let rem_st = (self.stereo_unlatch_limit_secs - self.stereo_only_secs).max(0.0);
            rem_sil.min(rem_st)
        } else if self.stereo_only_secs > 0.0 {
            (self.stereo_unlatch_limit_secs - self.stereo_only_secs).max(0.0)
        } else {
            let rem_rear = REAR_ONLY_UNLATCH_SECS - self.rear_only_secs;
            if rem_rear <= REAR_ONLY_COUNTDOWN_SECS {
                rem_rear.max(0.0)
            } else {
                0.0
            }
        };
        (rem_secs * 1000.0).ceil().max(0.0) as u32
    }

    #[inline]
    fn publish_telemetry(
        &mut self,
        frames: usize,
        in_peak: &[f32; NUM_CHANNELS],
        out_peak: &[f32; NUM_CHANNELS],
        in_sum_sq: &[f32; NUM_CHANNELS],
        out_sum_sq: &[f32; NUM_CHANNELS],
    ) {
        let Some(shm) = self.shm.as_ref() else {
            return;
        };
        if !shm.can_publish_telemetry() {
            return;
        }

        let inv_frames = 1.0 / (frames.max(1) as f32);
        let decay =
            (1.0 - (frames as f32) / (self.sample_rate * PEAK_RELEASE_SECS)).clamp(0.0, 0.995);
        let threshold = self.threshold;

        let mut active_ch_mask: u32 = 0;
        let mut any_in = false;
        let mut any_surround_in = false;

        let telemetry = shm.state().begin_telemetry_block();
        let meters = &shm.state().meters;
        for ch in 0..NUM_CHANNELS {
            let ip = in_peak[ch].max(self.meter_in_peak[ch] * decay);
            let op = out_peak[ch].max(self.meter_out_peak[ch] * decay);
            // The held peak decays by multiplication, so one Inf would never leave it.
            let ip_clean = if ip < 1.0e-9 || !ip.is_finite() {
                0.0
            } else {
                ip
            };
            let op_clean = if op < 1.0e-9 || !op.is_finite() {
                0.0
            } else {
                op
            };
            self.meter_in_peak[ch] = ip_clean;
            self.meter_out_peak[ch] = op_clean;

            let irms = (in_sum_sq[ch] * inv_frames).sqrt();
            let orms = (out_sum_sq[ch] * inv_frames).sqrt();

            meters.in_peak_bits[ch].store(ip_clean.to_bits(), Ordering::Relaxed);
            meters.out_peak_bits[ch].store(op_clean.to_bits(), Ordering::Relaxed);
            meters.in_rms_bits[ch].store(irms.to_bits(), Ordering::Relaxed);
            meters.out_rms_bits[ch].store(orms.to_bits(), Ordering::Relaxed);

            if ip_clean > threshold {
                active_ch_mask |= 1 << ch;
                any_in = true;
                if ch >= CH_C {
                    any_surround_in = true;
                }
            }
            if op_clean > threshold {
                active_ch_mask |= 1 << (ch + 8);
            }
        }

        let active_state = match self.mode {
            ControlMode::Bypass => ActiveState::Bypass,
            ControlMode::Force71Native => ActiveState::Force71,
            ControlMode::Force51ToSide => ActiveState::Force51ToSide,
            ControlMode::Auto => {
                if self.upmix.is_spreading() {
                    ActiveState::Stereo20Upmix
                } else if self.latched_71 && self.rear_presence.is_confirmed {
                    ActiveState::Auto71Latched
                } else if self.latched_71 {
                    ActiveState::Auto51Native
                } else if !any_in {
                    ActiveState::Idle
                } else if !any_surround_in {
                    ActiveState::Stereo20
                } else {
                    ActiveState::Auto51Redirect
                }
            }
        };

        let unlatch_remaining_ms = self.remaining_unlatch_ms();

        let st = &shm.state().state;
        st.active_state
            .store(active_state as u32, Ordering::Relaxed);
        st.latched_71
            .store(u32::from(self.latched_71), Ordering::Relaxed);
        st.redirect_mix_bits
            .store(self.redirect_mix.to_bits(), Ordering::Relaxed);
        st.sample_rate_hz
            .store(self.sample_rate.round() as u32, Ordering::Relaxed);
        st.unlatch_remaining_ms
            .store(unlatch_remaining_ms, Ordering::Relaxed);
        st.last_block_frames.store(frames as u32, Ordering::Relaxed);
        st.active_ch_mask.store(active_ch_mask, Ordering::Relaxed);
        st.total_frames.fetch_add(frames as u64, Ordering::Relaxed);
        let (upmix_status, upmix_error) = self.upmix.loader().status();
        st.upmix_status
            .store(upmix_status as u32, Ordering::Relaxed);
        st.upmix_error.store(upmix_error as u32, Ordering::Relaxed);
        telemetry.finish();
    }
}

#[inline]
unsafe fn write_c_str(dst: *mut c_void, src: &[u8]) {
    if dst.is_null() {
        return;
    }
    let out = dst as *mut u8;
    ptr::copy_nonoverlapping(src.as_ptr(), out, src.len());
    *out.add(src.len()) = 0;
}

extern "C" fn dispatcher(
    effect: *mut AEffect,
    opcode: i32,
    _index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize {
    if effect.is_null() {
        return 0;
    }
    unsafe {
        match opcode {
            EFF_OPEN => 0,
            EFF_CLOSE => {
                let obj = (*effect).object as *mut SmartRouterState;
                if !obj.is_null() {
                    drop(Box::from_raw(obj));
                    (*effect).object = ptr::null_mut();
                }
                drop(Box::from_raw(effect));
                0
            }
            EFF_SET_SAMPLE_RATE => {
                let obj = (*effect).object as *mut SmartRouterState;
                if !obj.is_null() {
                    (*obj).set_sample_rate(opt);
                }
                0
            }
            EFF_SET_BLOCK_SIZE => 0,
            EFF_MAINS_CHANGED => {
                if value == 0 {
                    let obj = (*effect).object as *mut SmartRouterState;
                    if !obj.is_null() {
                        (*obj).reset();
                    }
                }
                0
            }
            EFF_GET_PLUG_CATEGORY => PLUG_CATEG_EFFECT,
            EFF_GET_EFFECT_NAME => {
                write_c_str(ptr, b"XFiSmart51to71");
                1
            }
            EFF_GET_VENDOR_STRING => {
                write_c_str(ptr, b"JA_Tech");
                1
            }
            EFF_GET_PRODUCT_STRING => {
                write_c_str(ptr, b"X-Fi Smart 5.1/7.1 Router");
                1
            }
            EFF_GET_VENDOR_VERSION => PLUGIN_VERSION as isize,
            EFF_GET_VST_VERSION => 2400,
            EFF_START_PROCESS | EFF_STOP_PROCESS => 0,
            _ => 0,
        }
    }
}

extern "C" fn set_parameter(_effect: *mut AEffect, _index: i32, _parameter: f32) {}
extern "C" fn get_parameter(_effect: *mut AEffect, _index: i32) -> f32 {
    0.0
}

#[inline]
fn accumulate_meter(
    peak: &mut [f32; NUM_CHANNELS],
    sum_sq: &mut [f32; NUM_CHANNELS],
    ch: usize,
    s: f32,
) {
    let a = s.abs();
    if a > peak[ch] {
        peak[ch] = a;
    }
    sum_sq[ch] += s * s;
}

extern "C" fn process_replacing(
    effect: *mut AEffect,
    inputs: *const *const f32,
    outputs: *const *mut f32,
    sample_frames: i32,
) {
    if effect.is_null() || inputs.is_null() || outputs.is_null() || sample_frames <= 0 {
        return;
    }
    unsafe {
        let obj = (*effect).object as *mut SmartRouterState;
        if obj.is_null() {
            return;
        }
        let state = &mut *obj;

        let mut in_ptrs = [ptr::null::<f32>(); NUM_CHANNELS];
        let mut out_ptrs = [ptr::null_mut::<f32>(); NUM_CHANNELS];
        for ch in 0..NUM_CHANNELS {
            let ip = *inputs.add(ch);
            let op = *outputs.add(ch);
            if ip.is_null() || op.is_null() {
                return;
            }
            in_ptrs[ch] = ip;
            out_ptrs[ch] = op;
        }

        state.sync_control_from_shm();

        let frames = sample_frames as usize;
        let track_meters = state.claim_telemetry(frames);
        let mut in_peak = [0.0f32; NUM_CHANNELS];
        let mut out_peak = [0.0f32; NUM_CHANNELS];
        let mut in_sum_sq = [0.0f32; NUM_CHANNELS];
        let mut out_sum_sq = [0.0f32; NUM_CHANNELS];

        for i in 0..frames {
            if i % MAX_BLOCK == 0 {
                state.prepare_upmix(&in_ptrs, i, frames);
            }
            let l = *in_ptrs[CH_L].add(i);
            let r = *in_ptrs[CH_R].add(i);
            let c = *in_ptrs[CH_C].add(i);
            let lfe = *in_ptrs[CH_LFE].add(i);
            let rl = *in_ptrs[CH_RL].add(i);
            let rr = *in_ptrs[CH_RR].add(i);
            let sl = *in_ptrs[CH_SL].add(i);
            let sr = *in_ptrs[CH_SR].add(i);

            let (out_rl, out_rr, out_sl, out_sr) = state.step_sample(l, r, c, lfe, rl, rr, sl, sr);
            let mut out = [l, r, c, lfe, out_rl, out_rr, out_sl, out_sr];
            state.upmix.mix_into(i % MAX_BLOCK, &mut out);
            for (ch, sample) in out.iter().enumerate() {
                *out_ptrs[ch].add(i) = *sample;
            }

            if track_meters {
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_L, l);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_R, r);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_C, c);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_LFE, lfe);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RL, rl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RR, rr);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SL, sl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SR, sr);

                for (ch, sample) in out.iter().enumerate() {
                    accumulate_meter(&mut out_peak, &mut out_sum_sq, ch, *sample);
                }
            }
        }

        if track_meters {
            state.publish_telemetry(frames, &in_peak, &out_peak, &in_sum_sq, &out_sum_sq);
        }
    }
}

extern "C" fn process_accumulating(
    effect: *mut AEffect,
    inputs: *const *const f32,
    outputs: *const *mut f32,
    sample_frames: i32,
) {
    if effect.is_null() || inputs.is_null() || outputs.is_null() || sample_frames <= 0 {
        return;
    }
    unsafe {
        let obj = (*effect).object as *mut SmartRouterState;
        if obj.is_null() {
            return;
        }
        let state = &mut *obj;

        let mut in_ptrs = [ptr::null::<f32>(); NUM_CHANNELS];
        let mut out_ptrs = [ptr::null_mut::<f32>(); NUM_CHANNELS];
        for ch in 0..NUM_CHANNELS {
            let ip = *inputs.add(ch);
            let op = *outputs.add(ch);
            if ip.is_null() || op.is_null() {
                return;
            }
            in_ptrs[ch] = ip;
            out_ptrs[ch] = op;
        }

        state.sync_control_from_shm();

        let frames = sample_frames as usize;
        let track_meters = state.claim_telemetry(frames);
        let mut in_peak = [0.0f32; NUM_CHANNELS];
        let mut out_peak = [0.0f32; NUM_CHANNELS];
        let mut in_sum_sq = [0.0f32; NUM_CHANNELS];
        let mut out_sum_sq = [0.0f32; NUM_CHANNELS];

        for i in 0..frames {
            if i % MAX_BLOCK == 0 {
                state.prepare_upmix(&in_ptrs, i, frames);
            }
            let l = *in_ptrs[CH_L].add(i);
            let r = *in_ptrs[CH_R].add(i);
            let c = *in_ptrs[CH_C].add(i);
            let lfe = *in_ptrs[CH_LFE].add(i);
            let rl = *in_ptrs[CH_RL].add(i);
            let rr = *in_ptrs[CH_RR].add(i);
            let sl = *in_ptrs[CH_SL].add(i);
            let sr = *in_ptrs[CH_SR].add(i);

            let (out_rl, out_rr, out_sl, out_sr) = state.step_sample(l, r, c, lfe, rl, rr, sl, sr);

            let mut out = [l, r, c, lfe, out_rl, out_rr, out_sl, out_sr];
            state.upmix.mix_into(i % MAX_BLOCK, &mut out);
            for (ch, sample) in out.iter_mut().enumerate() {
                *sample += *out_ptrs[ch].add(i);
                *out_ptrs[ch].add(i) = *sample;
            }

            if track_meters {
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_L, l);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_R, r);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_C, c);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_LFE, lfe);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RL, rl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RR, rr);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SL, sl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SR, sr);

                // Measure actual accumulated output values written to buffer
                for (ch, sample) in out.iter().enumerate() {
                    accumulate_meter(&mut out_peak, &mut out_sum_sq, ch, *sample);
                }
            }
        }

        if track_meters {
            state.publish_telemetry(frames, &in_peak, &out_peak, &in_sum_sq, &out_sum_sq);
        }
    }
}

#[no_mangle]
pub extern "C" fn VSTPluginMain(_audio_master: AudioMasterCallback) -> *mut AEffect {
    let cfg = PersistedConfig::load_default();
    let shm = ShmHost::create_or_open(&cfg);
    let state = Box::new(SmartRouterState::new(
        DEFAULT_SAMPLE_RATE,
        cfg,
        shm,
        UpmixLoader::start(),
    ));
    let effect = Box::new(AEffect {
        magic: VST_MAGIC,
        dispatcher: Some(dispatcher),
        process: Some(process_accumulating),
        set_parameter: Some(set_parameter),
        get_parameter: Some(get_parameter),
        num_programs: 0,
        num_params: 0,
        num_inputs: NUM_CHANNELS as i32,
        num_outputs: NUM_CHANNELS as i32,
        flags: EFF_FLAGS_CAN_REPLACING,
        resvd1: 0,
        resvd2: 0,
        initial_delay: 0,
        real_qualities: 0,
        off_qualities: 0,
        io_ratio: 1.0,
        object: Box::into_raw(state) as *mut c_void,
        user: ptr::null_mut(),
        unique_id: i32::from_be_bytes(*b"X517"),
        version: PLUGIN_VERSION,
        process_replacing: Some(process_replacing),
        process_double_replacing: None,
        future: [0u8; 56],
    });
    Box::into_raw(effect)
}

#[cfg(not(test))]
#[no_mangle]
pub extern "C" fn main(audio_master: AudioMasterCallback) -> *mut AEffect {
    VSTPluginMain(audio_master)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xfi_shared_ipc::shm::ShmClient;

    fn run_block(state: &mut SmartRouterState, frames: usize, inp: [f32; 8]) -> [f32; 4] {
        let mut last = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..frames {
            last = state.step_sample(
                inp[0], inp[1], inp[2], inp[3], inp[4], inp[5], inp[6], inp[7],
            );
        }
        [last.0, last.1, last.2, last.3]
    }

    fn run_sine_side(state: &mut SmartRouterState, sr: f32, freq: f32, amp: f32, frames: usize) {
        for i in 0..frames {
            let v = amp * (core::f32::consts::TAU * freq * (i as f32) / sr).sin();
            state.step_sample(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, v, v);
        }
    }

    #[test]
    fn legacy_51_back_redirects_to_side() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        let out = run_block(&mut s, 4_800, [0.0, 0.0, 0.0, 0.0, 0.5, -0.4, 0.0, 0.0]);
        assert!(!s.latched_71);
        assert_eq!(out, [0.0, 0.0, 0.5, -0.4]);
    }

    #[test]
    fn modern_51_side_latches_and_passes_through() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_sine_side(&mut s, 48_000.0, 440.0, 0.3, 2_000);
        assert!(s.latched_71);
        let out = s.step_sample(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.3, -0.2);
        assert_eq!([out.0, out.1, out.2, out.3], [0.0, 0.0, 0.3, -0.2]);
    }

    #[test]
    fn dc_offset_on_side_never_latches() {
        for amp in [0.00026, 0.001, 0.01] {
            let mut s = SmartRouterState::new_standalone(48_000.0);
            run_block(&mut s, 48_000, [0.0, 0.0, 0.0, 0.0, 0.4, 0.0, amp, amp]);
            assert!(!s.latched_71, "latched on DC level {amp}");
        }
    }

    /// Plays `side(seconds)` on SL/SR over a 5.1 Back clip for one second.
    fn latches_on_side(sr: f32, side: impl Fn(f32) -> f32) -> bool {
        let mut s = SmartRouterState::new_standalone(sr);
        (0..sr as usize).any(|i| {
            let v = side(i as f32 / sr);
            s.step_sample(0.0, 0.0, 0.0, 0.0, 0.5, 0.5, v, v);
            s.latched_71
        })
    }

    /// Deterministic triangular noise with the given peak, like TPDF dither.
    fn dither(t: f32, peak: f32) -> f32 {
        let uniform = |salt: u32| {
            let mut x = t.to_bits().wrapping_add(salt).wrapping_mul(0x9E37_79B9);
            x ^= x >> 15;
            x = x.wrapping_mul(0x85EB_CA6B);
            x ^= x >> 13;
            (x >> 8) as f32 / 8_388_608.0 - 1.0
        };
        (uniform(1) + uniform(7)) * 0.5 * peak
    }

    #[test]
    fn dc_steps_with_dither_ramps_or_ringing_never_latch() {
        const LSB_24: f32 = 1.0 / 8_388_608.0;
        const LSB_16: f32 = 1.0 / 32_768.0;
        for sr in [44_100.0, 48_000.0, 192_000.0] {
            for level in [-0.5f32, 0.001, 0.003, 0.01, 0.1, 0.5] {
                for peak in [1.0e-7, 2.0 * LSB_24, 2.0 * LSB_16] {
                    assert!(
                        !latches_on_side(sr, |t| level + dither(t, peak)),
                        "step {level} with noise {peak} at {sr}"
                    );
                }
                for (rise, hold, fall) in [
                    (0.0, 0.05, 0.0),
                    (0.01, 9.0, 0.0),
                    (0.01, 0.04, 0.015),
                    (0.01, 0.015, 0.02),
                ] {
                    // Repeats, because separate pulses must not add up either.
                    let pulse = |time: f32| {
                        let t = if hold < 1.0 { time % 0.2 } else { time };
                        let up = if rise > 0.0 { (t / rise).min(1.0) } else { 1.0 };
                        let after = t - rise - hold;
                        let down = if after <= 0.0 {
                            1.0
                        } else if fall > 0.0 {
                            (1.0 - after / fall).max(0.0)
                        } else {
                            0.0
                        };
                        level * up.min(down) + dither(time, 2.0 * LSB_24)
                    };
                    assert!(
                        !latches_on_side(sr, pulse),
                        "pulse {level} rise {rise} hold {hold} fall {fall} at {sr}"
                    );
                }
                // A band-limited edge overshoots and rings for about a millisecond.
                let ringing = |t: f32| {
                    let ring = (-t * 4_000.0).exp() * (t * 50_000.0).cos();
                    level * (1.0 - 0.2 * ring) + dither(t, 2.0 * LSB_24)
                };
                assert!(
                    !latches_on_side(sr, ringing),
                    "ringing step {level} at {sr}"
                );
            }
        }
    }

    #[test]
    fn a_dc_step_does_not_shorten_the_attack_of_a_later_glitch() {
        let side = |t: f32| {
            if t < 0.06 {
                0.5
            } else if (0.12..0.127).contains(&t) {
                0.4 * (core::f32::consts::TAU * 1_000.0 * t).sin()
            } else {
                0.0
            }
        };
        assert!(!latches_on_side(48_000.0, side));
    }

    #[test]
    fn tones_on_a_dc_offset_still_latch() {
        for sr in [44_100.0, 48_000.0, 192_000.0] {
            for freq in [16.0, 25.0, 40.0, 60.0, 1_000.0, 15_000.0] {
                for dc in [0.0, 0.01, -0.1] {
                    let tone = |t: f32| dc + 0.002 * (core::f32::consts::TAU * freq * t).sin();
                    assert!(latches_on_side(sr, tone), "{freq} Hz on {dc} at {sr}");
                }
            }
        }
    }

    #[test]
    fn non_finite_side_samples_do_not_block_later_latching() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut s = SmartRouterState::new_standalone(48_000.0);
            run_block(&mut s, 3, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, bad, bad]);
            assert!(!s.latched_71);
            run_sine_side(&mut s, 48_000.0, 440.0, 0.3, 2_000);
            assert!(s.latched_71, "blocked after {bad}");
        }

        // Finite samples can still overflow the filter difference.
        let mut s = SmartRouterState::new_standalone(8_000.0);
        for i in 0..200 {
            let v = if i % 2 == 0 { f32::MAX } else { f32::MIN };
            s.step_sample(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, v, v);
        }
        assert!(s.side_detectors.iter().all(|d| d.dc_low_pass.is_finite()));
    }

    #[test]
    fn infinite_sample_does_not_stick_in_the_peak_meter() {
        let name = format!("Local\\JA_XFi_VST_InfPeak_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm");
        let client = ShmClient::open_named_for_test(&name).expect("open test shm");
        let mut s = SmartRouterState::new(48_000.0, cfg, Some(host), UpmixLoader::idle());
        let none = [0.0f32; NUM_CHANNELS];
        for peak in [f32::INFINITY, 0.5] {
            let mut in_peak = none;
            in_peak[CH_SL] = peak;
            s.publish_telemetry(480, &in_peak, &in_peak, &none, &none);
        }
        let snap = client.state().read_snapshot();
        assert_eq!((snap.in_peak[CH_SL], snap.out_peak[CH_SL]), (0.5, 0.5));
    }

    #[test]
    fn low_freq_near_threshold_sine_latches_quickly() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        // 50 Hz sine at amplitude 0.00035 (-69.1 dBFS, just above -72 dBFS) must latch within 1s
        run_sine_side(&mut s, 48_000.0, 50.0, 0.00035, 48_000);
        assert!(s.latched_71);

        // 40-60 Hz loud sine amp 0.5 latches in ~10-15 ms
        let mut s2 = SmartRouterState::new_standalone(48_000.0);
        run_sine_side(&mut s2, 48_000.0, 50.0, 0.5, 960);
        assert!(s2.latched_71);
    }

    #[test]
    fn subthreshold_noise_does_not_false_latch() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        // Deterministic pseudo-random noise at -76 dBFS RMS (~1.58e-4)
        let mut seed = 0x1234_5678_u32;
        for _ in 0..48_000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u1 = ((seed >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u2 = ((seed >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0;
            // Sum of 2 uniforms scaled to ~ -76 dBFS RMS
            let sample = (u1 + u2) * 1.9e-4;
            s.step_sample(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, sample, -sample);
        }
        assert!(!s.latched_71);
    }

    #[test]
    fn short_side_glitch_does_not_false_latch() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_sine_side(&mut s, 48_000.0, 1000.0, 0.4, 100);
        assert!(!s.latched_71);
        run_block(&mut s, 500, [0.0; 8]);
        assert!(!s.latched_71);
        assert_eq!(s.side_attack_score, 0);
    }

    #[test]
    fn native_71_latch_holds_during_side_dropout() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_sine_side(&mut s, 48_000.0, 440.0, 0.2, 1000);
        assert!(s.latched_71);
        let out = run_block(
            &mut s,
            48_000 * 3,
            [0.0, 0.0, 0.1, 0.0, 0.4, -0.4, 0.0, 0.0],
        );
        assert!(s.latched_71);
        assert_eq!(s.remaining_unlatch_ms(), 0);
        assert_eq!(out, [0.4, -0.4, 0.0, 0.0]);
    }

    #[test]
    fn unlatches_after_silence_and_preserves_time_across_sample_rate_change() {
        // B5 fixture: 2.0s silence @ 48 kHz + 0.6s @ 96 kHz = 2.6s -> must unlatch (> 2.5s)
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_sine_side(&mut s, 48_000.0, 440.0, 0.3, 1_500);
        assert!(s.latched_71);
        run_block(&mut s, 48_000 * 2, [0.0; 8]);
        assert!(s.latched_71);
        s.set_sample_rate(96_000.0);
        run_block(&mut s, (96_000.0 * 0.6) as usize, [0.0; 8]);
        assert!(!s.latched_71);

        // Reverse direction: 1.5s @ 96 kHz + 1.1s @ 48 kHz = 2.6s -> must unlatch
        let mut s2 = SmartRouterState::new_standalone(96_000.0);
        run_sine_side(&mut s2, 96_000.0, 440.0, 0.3, 3_000);
        assert!(s2.latched_71);
        run_block(&mut s2, (96_000.0 * 1.5) as usize, [0.0; 8]);
        assert!(s2.latched_71);
        s2.set_sample_rate(48_000.0);
        run_block(&mut s2, (48_000.0 * 1.1) as usize, [0.0; 8]);
        assert!(!s2.latched_71);
    }

    #[test]
    fn stereo_20_background_unlatches_71_after_stereo_timeout() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_sine_side(&mut s, 48_000.0, 440.0, 0.3, 1_500);
        assert!(s.latched_71);
        // 4.0s stereo 2.0 only -> still latched
        run_block(
            &mut s,
            48_000 * 4,
            [0.25, -0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        );
        assert!(s.latched_71);
        // Countdown reports remaining stereo tier (~1000 ms)
        assert!((900..=1100).contains(&s.remaining_unlatch_ms()));
        // Total 5.1s stereo only -> unlatched!
        run_block(
            &mut s,
            (48_000.0 * 1.1) as usize,
            [0.25, -0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        );
        assert!(!s.latched_71);
        let out = run_block(&mut s, 2_000, [0.0, 0.0, 0.0, 0.0, 0.5, -0.5, 0.0, 0.0]);
        assert_eq!(out, [0.0, 0.0, 0.5, -0.5]);
    }

    const REAR_ONLY: [f32; 8] = [0.1, 0.1, 0.1, 0.0, 0.3, -0.2, 0.0, 0.0];
    const DIALOGUE: [f32; 8] = [0.0, 0.0, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0];

    fn latched_state(sr: f32) -> SmartRouterState {
        let mut s = SmartRouterState::new_standalone(sr);
        run_sine_side(&mut s, sr, 440.0, 0.3, (sr * 0.05) as usize);
        assert!(s.latched_71);
        s
    }

    fn run_secs(state: &mut SmartRouterState, secs: f32, inp: [f32; 8]) -> [f32; 4] {
        let frames = (state.sample_rate * secs).round() as usize;
        run_block(state, frames, inp)
    }

    #[test]
    fn a_71_latch_left_over_from_another_track_ends_during_a_51_film() {
        for (rl, rr) in [(0.3, -0.2), (0.3, 0.0), (0.0, -0.2)] {
            let film = [0.1, 0.1, 0.1, 0.0, rl, rr, 0.0, 0.0];
            let mut s = latched_state(48_000.0);
            run_secs(&mut s, 7.9, film);
            assert!(s.latched_71);
            let out = run_secs(&mut s, 0.2, film);
            assert!(!s.latched_71);
            assert_eq!(out, [0.0, 0.0, rl, rr]);
        }
    }

    #[test]
    fn dialogue_pauses_the_rear_only_count() {
        let mut s = latched_state(8_000.0);
        run_secs(&mut s, 600.0, DIALOGUE);
        assert!(s.latched_71);
        run_secs(&mut s, 10.0, [0.0, 0.0, 0.0, 0.2, 0.0, 0.0, 0.0, 0.0]);
        assert!(s.latched_71);
        run_secs(&mut s, 5.0, REAR_ONLY);
        run_secs(&mut s, 60.0, DIALOGUE);
        assert!(s.latched_71);
        run_secs(&mut s, 2.9, REAR_ONLY);
        assert!(s.latched_71);
        run_secs(&mut s, 0.2, REAR_ONLY);
        assert!(!s.latched_71);
    }

    #[test]
    fn side_audio_or_a_mode_change_restarts_the_rear_only_count() {
        let mut s = latched_state(48_000.0);
        run_secs(&mut s, 7.0, REAR_ONLY);
        run_sine_side(&mut s, 48_000.0, 440.0, 0.01, 500);
        run_secs(&mut s, 7.9, REAR_ONLY);
        assert!(s.latched_71);

        s.mode = ControlMode::Force71Native;
        run_secs(&mut s, 0.1, REAR_ONLY);
        assert_eq!(s.rear_only_secs, 0.0);
        s.mode = ControlMode::Auto;
        run_sine_side(&mut s, 48_000.0, 440.0, 0.3, 2_000);
        run_secs(&mut s, 7.9, REAR_ONLY);
        assert!(s.latched_71);
    }

    #[test]
    fn the_rear_only_count_survives_a_sample_rate_change() {
        let mut s = latched_state(48_000.0);
        run_secs(&mut s, 5.0, REAR_ONLY);
        s.set_sample_rate(96_000.0);
        run_secs(&mut s, 2.9, REAR_ONLY);
        assert!(s.latched_71);
        run_secs(&mut s, 0.2, REAR_ONLY);
        assert!(!s.latched_71);
    }

    #[test]
    fn the_rear_only_countdown_is_shown_for_the_last_four_seconds() {
        let mut s = latched_state(48_000.0);
        run_secs(&mut s, 3.9, REAR_ONLY);
        assert_eq!(s.remaining_unlatch_ms(), 0);
        run_secs(&mut s, 0.6, REAR_ONLY);
        assert!((3_490..=3_510).contains(&s.remaining_unlatch_ms()));
        run_secs(&mut s, 3.4, REAR_ONLY);
        assert!((90..=110).contains(&s.remaining_unlatch_ms()));
        run_secs(&mut s, 0.2, REAR_ONLY);
        assert_eq!(s.remaining_unlatch_ms(), 0);
    }

    #[test]
    fn ending_a_latch_by_rear_only_makes_no_step() {
        let mut s = latched_state(48_000.0);
        let mut last = run_secs(&mut s, 7.9, REAR_ONLY);
        let mut largest = 0.0f32;
        for _ in 0..9_600 {
            let now = run_block(&mut s, 1, REAR_ONLY);
            for ch in 0..4 {
                largest = largest.max((now[ch] - last[ch]).abs());
            }
            last = now;
        }
        assert_eq!(last, [0.0, 0.0, 0.3, -0.2]);
        // 0.3 faded over 20 ms at 48 kHz moves by 0.3 / 960 per sample.
        assert!(largest < 0.3 / 900.0, "step of {largest}");
    }

    /// Plays a tone on the sides while the other channels hold `rest`.
    fn run_side_secs(state: &mut SmartRouterState, secs: f32, rest: [f32; 6]) {
        let sr = state.sample_rate;
        for i in 0..(sr * secs).round() as usize {
            let v = 0.3 * (core::f32::consts::TAU * 440.0 * (i as f32) / sr).sin();
            let [l, r, c, lfe, rl, rr] = rest;
            state.step_sample(l, r, c, lfe, rl, rr, v, v);
        }
    }

    const FILM_51: [f32; 6] = [0.1, 0.1, 0.2, 0.1, 0.0, 0.0];
    const FILM_71: [f32; 6] = [0.1, 0.1, 0.2, 0.1, 0.3, -0.2];
    // The rear of a real 7.1 film in a pause: below the threshold, but not digital silence.
    const FILM_71_REAR_PAUSE: [f32; 6] = [0.1, 0.1, 0.2, 0.1, 1e-5, -1e-5];

    #[test]
    fn only_rear_and_side_together_are_named_71() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_side_secs(&mut s, 60.0, FILM_51);
        assert!(s.latched_71 && !s.rear_presence.is_confirmed);

        for (rl, rr) in [(0.3, -0.2), (0.3, 0.0), (0.0, -0.2)] {
            let mut s = SmartRouterState::new_standalone(48_000.0);
            run_side_secs(&mut s, 0.1, [0.1, 0.1, 0.2, 0.1, rl, rr]);
            assert!(s.latched_71 && s.rear_presence.is_confirmed);
        }

        let mut s = latched_state(48_000.0);
        run_side_secs(&mut s, 0.008, FILM_71);
        assert!(!s.rear_presence.is_confirmed, "a click is not a channel");
    }

    #[test]
    fn a_71_film_keeps_its_name_while_the_rear_pauses() {
        let mut s = latched_state(8_000.0);
        run_side_secs(&mut s, 0.1, FILM_71);
        for _ in 0..3 {
            // The detector hears the sides for another 0.1 s after they stop.
            run_side_secs(&mut s, 59.5, FILM_71_REAR_PAUSE);
            run_secs(&mut s, 60.0, DIALOGUE);
            assert!(s.rear_presence.is_confirmed);
            // The rear alone is enough to start the pause over.
            run_secs(&mut s, 0.1, REAR_ONLY);
        }
        run_side_secs(&mut s, 60.5, FILM_71_REAR_PAUSE);
        assert!(s.latched_71 && !s.rear_presence.is_confirmed);
        run_side_secs(&mut s, 0.1, FILM_71);
        assert!(s.rear_presence.is_confirmed);
    }

    #[test]
    fn a_51_side_film_after_a_71_one_loses_the_71_name_within_seconds() {
        let mut s = latched_state(48_000.0);
        run_side_secs(&mut s, 0.1, FILM_71);
        // The detector hears the sides for another 0.1 s after they stop.
        run_side_secs(&mut s, 4.8, FILM_51);
        run_secs(&mut s, 10.0, DIALOGUE);
        run_side_secs(&mut s, 0.05, FILM_51);
        assert!(s.rear_presence.is_confirmed, "dialogue is not counted");
        run_side_secs(&mut s, 0.25, FILM_51);
        assert!(s.latched_71 && !s.rear_presence.is_confirmed);

        // One sample of noise on either rear channel shows that the channel exists.
        for (rl, rr) in [(1e-5, 0.0), (0.0, 1e-5)] {
            run_side_secs(&mut s, 0.1, FILM_71);
            for _ in 0..3 {
                run_side_secs(&mut s, 4.9, FILM_51);
                s.step_sample(0.1, 0.1, 0.2, 0.1, rl, rr, 0.3, 0.3);
                assert!(s.rear_presence.is_confirmed);
            }
            run_side_secs(&mut s, 5.1, FILM_51);
            assert!(!s.rear_presence.is_confirmed);
        }
    }

    #[test]
    fn a_51_back_film_after_a_51_side_one_is_never_named_71() {
        let mut s = latched_state(48_000.0);
        run_side_secs(&mut s, 1.0, FILM_51);
        for _ in 0..90 {
            run_secs(&mut s, 0.1, REAR_ONLY);
            assert!(!s.rear_presence.is_confirmed);
        }
        assert!(!s.latched_71);
    }

    #[test]
    fn the_end_of_a_latch_forgets_the_71_name() {
        let mut s = latched_state(48_000.0);
        run_side_secs(&mut s, 0.1, FILM_71);
        assert!(s.rear_presence.is_confirmed);
        run_secs(&mut s, 3.0, [0.0; 8]);
        assert!(!s.latched_71);
        run_side_secs(&mut s, 0.1, FILM_51);
        assert!(s.latched_71 && !s.rear_presence.is_confirmed);
    }

    #[test]
    fn headroom_soft_limits_rear_plus_side_overlap() {
        // B6 fixture: Rear 0.90 + Side 0.50 in Force 5.1 -> must be <= 1.0 FS (no 1.40 clipping!)
        let cfg = PersistedConfig {
            mode: ControlMode::Force51ToSide,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
            stereo_upmix: false,
        };
        let mut s = SmartRouterState::new(48_000.0, cfg, None, UpmixLoader::idle());
        let out = run_block(&mut s, 100, [0.0, 0.0, 0.0, 0.0, 0.90, -0.90, 0.50, -0.50]);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 0.0);
        assert!(out[2] > 0.95 && out[2] <= 1.0, "out_sl={}", out[2]);
        assert!(out[3] < -0.95 && out[3] >= -1.0, "out_sr={}", out[3]);

        // Pure single-source 5.1 Legacy (Rear 0.98, Side 0.0) stays unity gain (exact 0.98)
        let solo = run_block(&mut s, 10, [0.0, 0.0, 0.0, 0.0, 0.98, -0.98, 0.0, 0.0]);
        assert_eq!(solo, [0.0, 0.0, 0.98, -0.98]);
    }

    #[test]
    fn overlap_remains_continuous_at_zero_and_at_end_of_fade() {
        for polarity in [-1.0, 1.0] {
            for rear in [-0.000001, 0.0, 0.000001] {
                let actual = mix_side(polarity, rear);
                assert!((actual - polarity).abs() < 0.00001);
                assert!(actual.abs() <= 1.0);
            }
        }
        assert_eq!(mix_side(-0.0, 0.0).to_bits(), (-0.0f32).to_bits());
    }

    #[test]
    fn a_source_above_full_scale_has_no_step_where_the_other_one_starts() {
        const STEP: f32 = 1.0e-4;
        for loud in [1.0, 1.05, 1.2, 2.0, 4.0] {
            for loud in [loud, -loud] {
                let mut previous = mix_side(loud, -0.5);
                for i in -4999..=5000 {
                    let quiet = i as f32 * STEP;
                    let out = mix_side(loud, quiet);
                    assert_eq!(out.to_bits(), mix_side(quiet, loud).to_bits());
                    assert!(out.abs() <= loud.abs(), "{loud} + {quiet} = {out}");
                    // Twice the input step, plus rounding.
                    let jump = (out - previous).abs();
                    assert!(jump < 2.5 * STEP, "{loud} + {quiet}: jump {jump}");
                    previous = out;
                }
            }
        }
    }

    #[test]
    fn the_end_of_the_fade_is_smooth_for_a_side_above_full_scale() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        // Fills the detector, so the fade runs from redirect to native.
        let mut previous = 1.2;
        for i in 0..4_000 {
            let side = if i < 960 {
                1.2 * (i as f32 * 0.13).sin()
            } else {
                1.2
            };
            let (_, _, sl, _) = s.step_sample(0.0, 0.0, 0.0, 0.0, 0.3, 0.3, side, side);
            if i > 960 {
                assert!(
                    (sl - previous).abs() < 0.01,
                    "sample {i}: {previous} -> {sl}"
                );
            }
            previous = sl;
        }
        assert!(s.latched_71 && s.redirect_mix == 0.0);
        assert_eq!(previous, 1.2);
    }

    #[test]
    fn stereo_20_and_bypass_preserve_exact_bits_including_negative_zero() {
        let mut s_bypass = SmartRouterState::new(
            48_000.0,
            PersistedConfig {
                mode: ControlMode::Bypass,
                unlatch_silence_ms: 2500,
                threshold_db_x10: -720,
                stereo_upmix: false,
            },
            None,
            UpmixLoader::idle(),
        );
        let nz = -0.0_f32;
        let out = s_bypass.step_sample(nz, 0.25, nz, 0.0, nz, 0.3333333, -0.4444444, nz);
        assert_eq!(out.0.to_bits(), nz.to_bits());
        assert_eq!(out.1.to_bits(), 0.3333333_f32.to_bits());
        assert_eq!(out.2.to_bits(), (-0.4444444_f32).to_bits());
        assert_eq!(out.3.to_bits(), nz.to_bits());

        let mut s_auto = SmartRouterState::new_standalone(48_000.0);
        let out2 = s_auto.step_sample(0.1, -0.2, 0.0, 0.0, nz, 0.0, nz, nz);
        assert_eq!(out2.0.to_bits(), nz.to_bits());
        assert_eq!(out2.1.to_bits(), 0.0_f32.to_bits());
        assert_eq!(out2.2.to_bits(), nz.to_bits());
        assert_eq!(out2.3.to_bits(), nz.to_bits());
    }

    #[test]
    fn force_71_native_passthrough() {
        let cfg = PersistedConfig {
            mode: ControlMode::Force71Native,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
            stereo_upmix: false,
        };
        let mut s = SmartRouterState::new(48_000.0, cfg, None, UpmixLoader::idle());
        let out = run_block(&mut s, 500, [0.0, 0.0, 0.0, 0.0, 0.5, -0.5, 0.0, 0.0]);
        assert_eq!(out, [0.5, -0.5, 0.0, 0.0]);
    }

    #[test]
    fn dynamic_unlatch_silence_ms_applies() {
        let name = format!("Local\\JA_XFi_VST_Unlatch_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm");
        let client = ShmClient::open_named_for_test(&name).expect("open test shm");
        let mut s = SmartRouterState::new(48_000.0, cfg, Some(host), UpmixLoader::idle());

        client.state().apply_control(ControlMode::Auto, 500, -720);
        s.sync_control_from_shm();
        assert_eq!(s.unlatch_ms, 500);
        assert!((s.silence_limit_secs - 0.5).abs() < 1e-9);

        run_sine_side(&mut s, 48_000.0, 440.0, 0.4, 1_500);
        assert!(s.latched_71);
        run_block(&mut s, 23_900, [0.0; 8]);
        assert!(s.latched_71);
        run_block(&mut s, 200, [0.0; 8]);
        assert!(!s.latched_71);
    }

    #[test]
    fn mode_switch_crossfades_click_free() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        assert_eq!(s.redirect_mix, 1.0);
        s.mode = ControlMode::Force71Native;
        let first = s.step_sample(0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0);
        assert!(first.0 > 0.0 && first.0 < 0.01);
        assert!(first.2 > 0.99 && first.2 < 1.0);
        let settled = run_block(&mut s, 2_000, [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
        assert_eq!(settled, [1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn telemetry_publishes_peak_rms_and_state() {
        let name = format!("Local\\JA_XFi_VST_Telem_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm");
        let client = ShmClient::open_named_for_test(&name).expect("open test shm");
        let mut s = SmartRouterState::new(48_000.0, cfg, Some(host), UpmixLoader::idle());

        let frames = 480usize;
        let mut in_peak = [0.0f32; NUM_CHANNELS];
        let mut out_peak = [0.0f32; NUM_CHANNELS];
        let mut in_sum_sq = [0.0f32; NUM_CHANNELS];
        let mut out_sum_sq = [0.0f32; NUM_CHANNELS];

        for _ in 0..frames {
            let rl = 0.5f32;
            let rr = -0.25f32;
            let (orl, orr, osl, osr) = s.step_sample(0.0, 0.0, 0.0, 0.0, rl, rr, 0.0, 0.0);
            accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RL, rl);
            accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RR, rr);
            accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_RL, orl);
            accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_RR, orr);
            accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_SL, osl);
            accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_SR, osr);
        }
        s.publish_telemetry(frames, &in_peak, &out_peak, &in_sum_sq, &out_sum_sq);

        let snap = client.state().read_snapshot();
        assert_eq!(snap.active_state, ActiveState::Auto51Redirect);
        assert_eq!(snap.heartbeat, 1);
        assert_eq!(snap.total_frames, frames as u64);
        assert_eq!(snap.sample_rate_hz, 48_000);
        assert!((snap.in_peak[CH_RL] - 0.5).abs() < 1e-5);
        assert!((snap.out_peak[CH_SL] - 0.5).abs() < 1e-5);
        assert!((snap.out_peak[CH_RL] - 0.0).abs() < 1e-5);
        assert!((snap.in_rms[CH_RR] - 0.25).abs() < 1e-5);
        assert!((snap.out_rms[CH_SR] - 0.25).abs() < 1e-5);
    }
}
