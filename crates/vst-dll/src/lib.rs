use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::Ordering;

use xfi_shared_ipc::config::PersistedConfig;
use xfi_shared_ipc::shm::ShmHost;
use xfi_shared_ipc::{
    clamp_unlatch_ms, db_x10_to_linear, ActiveState, ControlMode, DEFAULT_SAMPLE_RATE_HZ,
    DEFAULT_THRESHOLD_DB_X10, NUM_CHANNELS,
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

// Routing parameters
const FADE_SECS: f32 = 0.020;
const SIDE_ATTACK_SECS: f32 = 0.010;
const PEAK_RELEASE_SECS: f32 = 0.080;
const DEFAULT_SAMPLE_RATE: f32 = DEFAULT_SAMPLE_RATE_HZ as f32;
const PLUGIN_VERSION: i32 = 1210;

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

struct SmartRouterState {
    sample_rate: f32,
    unlatch_ms: u32,
    threshold: f32,
    mode: ControlMode,
    silence_limit_samples: u64,
    silence_samples: u64,
    stereo_unlatch_limit_samples: u64,
    stereo_only_samples: u64,
    side_attack_limit_samples: u32,
    side_attack_samples: u32,
    fade_step: f32,
    redirect_mix: f32, // 1.0 = redirect RL/RR -> SL/SR, 0.0 = native 7.1 passthrough
    latched_71: bool,
    last_control_seq: u32,
    meter_in_peak: [f32; NUM_CHANNELS],
    meter_out_peak: [f32; NUM_CHANNELS],
    shm: Option<ShmHost>,
}

impl SmartRouterState {
    fn new(sample_rate: f32, cfg: PersistedConfig, shm: Option<ShmHost>) -> Self {
        let mut s = Self {
            sample_rate: DEFAULT_SAMPLE_RATE,
            unlatch_ms: clamp_unlatch_ms(cfg.unlatch_silence_ms),
            threshold: db_x10_to_linear(cfg.threshold_db_x10),
            mode: cfg.mode,
            silence_limit_samples: 0,
            silence_samples: 0,
            stereo_unlatch_limit_samples: 0,
            stereo_only_samples: 0,
            side_attack_limit_samples: 1,
            side_attack_samples: 0,
            fade_step: 1.0,
            redirect_mix: if matches!(cfg.mode, ControlMode::Force71Native | ControlMode::Bypass) {
                0.0
            } else {
                1.0
            },
            latched_71: false,
            last_control_seq: 0,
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
                threshold_db_x10: DEFAULT_THRESHOLD_DB_X10,
            },
            None,
        )
    }

    #[inline]
    fn recompute_timings(&mut self) {
        self.silence_limit_samples =
            ((self.sample_rate as f64) * (self.unlatch_ms as f64) / 1000.0) as u64;
        let stereo_ms = self.unlatch_ms.saturating_mul(2).max(5_000);
        self.stereo_unlatch_limit_samples =
            ((self.sample_rate as f64) * (stereo_ms as f64) / 1000.0) as u64;
        self.side_attack_limit_samples = (self.sample_rate * SIDE_ATTACK_SECS).round().max(1.0) as u32;
        self.fade_step = 1.0 / (self.sample_rate * FADE_SECS).max(1.0);
    }

    #[inline]
    fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = if sr.is_finite() {
            sr.clamp(8_000.0, 384_000.0)
        } else {
            DEFAULT_SAMPLE_RATE
        };
        self.recompute_timings();
    }

    #[inline]
    fn reset(&mut self) {
        self.latched_71 = false;
        self.silence_samples = 0;
        self.stereo_only_samples = 0;
        self.side_attack_samples = 0;
        self.redirect_mix = match self.mode {
            ControlMode::Force71Native | ControlMode::Bypass => 0.0,
            ControlMode::Auto | ControlMode::Force51ToSide => 1.0,
        };
        self.meter_in_peak = [0.0; NUM_CHANNELS];
        self.meter_out_peak = [0.0; NUM_CHANNELS];
    }

    /// Reads control parameters once per audio block (lock-free, Relaxed).
    /// Only updates derived fields when control_seq changes.
    #[inline]
    fn sync_control_from_shm(&mut self) {
        let Some(shm) = self.shm.as_ref() else {
            return;
        };
        let ctrl = &shm.state().control;
        let seq = ctrl.control_seq.load(Ordering::Acquire);
        if seq == self.last_control_seq {
            return;
        }
        self.last_control_seq = seq;

        let new_mode = ControlMode::from_u32(ctrl.mode.load(Ordering::Relaxed));
        let new_unlatch_ms = clamp_unlatch_ms(ctrl.unlatch_silence_ms.load(Ordering::Relaxed));
        let thresh_raw = f32::from_bits(ctrl.threshold_linear_bits.load(Ordering::Relaxed));
        let new_thresh = if thresh_raw.is_finite() && thresh_raw > 0.0 {
            thresh_raw.clamp(1.0e-6, 0.5)
        } else {
            db_x10_to_linear(DEFAULT_THRESHOLD_DB_X10)
        };

        if new_mode != self.mode {
            self.mode = new_mode;
            self.latched_71 = false;
            self.silence_samples = 0;
            self.stereo_only_samples = 0;
            self.side_attack_samples = 0;
        }
        self.unlatch_ms = new_unlatch_ms;
        self.threshold = new_thresh;
        self.recompute_timings();
    }

    #[inline]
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
                let side_active = sl.abs() > threshold || sr.abs() > threshold;
                if side_active {
                    if !self.latched_71 {
                        self.side_attack_samples = self.side_attack_samples.saturating_add(1);
                        if self.side_attack_samples >= self.side_attack_limit_samples {
                            self.latched_71 = true;
                            self.silence_samples = 0;
                            self.stereo_only_samples = 0;
                        }
                    } else {
                        self.silence_samples = 0;
                        self.stereo_only_samples = 0;
                    }
                } else if !self.latched_71 {
                    self.side_attack_samples = self.side_attack_samples.saturating_sub(1);
                } else {
                    let multichannel_active = c.abs() > threshold
                        || lfe.abs() > threshold
                        || rl.abs() > threshold
                        || rr.abs() > threshold;
                    let front_lr_active = l.abs() > threshold || r.abs() > threshold;
                    if multichannel_active {
                        self.silence_samples = 0;
                        self.stereo_only_samples = 0;
                    } else if front_lr_active {
                        self.silence_samples = 0;
                        self.stereo_only_samples = self.stereo_only_samples.saturating_add(1);
                        if self.stereo_only_samples >= self.stereo_unlatch_limit_samples {
                            self.latched_71 = false;
                            self.silence_samples = 0;
                            self.stereo_only_samples = 0;
                            self.side_attack_samples = 0;
                        }
                    } else {
                        self.silence_samples = self.silence_samples.saturating_add(1);
                        self.stereo_only_samples = self.stereo_only_samples.saturating_add(1);
                        if self.silence_samples >= self.silence_limit_samples
                            || self.stereo_only_samples >= self.stereo_unlatch_limit_samples
                        {
                            self.latched_71 = false;
                            self.silence_samples = 0;
                            self.stereo_only_samples = 0;
                            self.side_attack_samples = 0;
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
                self.latched_71 = false;
                self.silence_samples = 0;
                self.stereo_only_samples = 0;
                self.side_attack_samples = 0;
                0.0
            }
            ControlMode::Force51ToSide => {
                self.latched_71 = false;
                self.silence_samples = 0;
                self.stereo_only_samples = 0;
                self.side_attack_samples = 0;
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
            (rl, rr, sl, sr)
        } else if mix >= 1.0 {
            (0.0, 0.0, sl + rl, sr + rr)
        } else {
            let keep = 1.0 - mix;
            (rl * keep, rr * keep, sl + rl * mix, sr + rr * mix)
        }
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

        let inv_frames = 1.0 / (frames.max(1) as f32);
        let decay = (1.0 - (frames as f32) / (self.sample_rate * PEAK_RELEASE_SECS))
            .clamp(0.0, 0.995);
        let threshold = self.threshold;

        let mut active_ch_mask: u32 = 0;
        let mut any_in = false;
        let mut any_surround_in = false;

        let meters = &shm.state().meters;
        for ch in 0..NUM_CHANNELS {
            let ip = in_peak[ch].max(self.meter_in_peak[ch] * decay);
            let op = out_peak[ch].max(self.meter_out_peak[ch] * decay);
            let ip_clean = if ip < 1.0e-9 { 0.0 } else { ip };
            let op_clean = if op < 1.0e-9 { 0.0 } else { op };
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
                if self.latched_71 {
                    ActiveState::Auto71Latched
                } else if !any_in {
                    ActiveState::Idle
                } else if !any_surround_in {
                    ActiveState::Stereo20
                } else {
                    ActiveState::Auto51Redirect
                }
            }
        };

        let unlatch_remaining_ms = if self.mode == ControlMode::Auto && self.latched_71 {
            let rem_samples = if self.silence_samples > 0 {
                self.silence_limit_samples
                    .saturating_sub(self.silence_samples)
                    .min(
                        self.stereo_unlatch_limit_samples
                            .saturating_sub(self.stereo_only_samples),
                    )
            } else if self.stereo_only_samples > 0 {
                self.stereo_unlatch_limit_samples
                    .saturating_sub(self.stereo_only_samples)
            } else {
                self.silence_limit_samples
            };
            ((rem_samples as f64) * 1000.0 / (self.sample_rate as f64))
                .ceil()
                .max(0.0) as u32
        } else {
            0
        };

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
        st.last_block_frames
            .store(frames as u32, Ordering::Relaxed);
        st.active_ch_mask.store(active_ch_mask, Ordering::Relaxed);
        st.total_frames.fetch_add(frames as u64, Ordering::Relaxed);
        st.heartbeat.fetch_add(1, Ordering::Release);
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
fn accumulate_meter(peak: &mut [f32; NUM_CHANNELS], sum_sq: &mut [f32; NUM_CHANNELS], ch: usize, s: f32) {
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
        let track_meters = state.shm.is_some();
        let mut in_peak = [0.0f32; NUM_CHANNELS];
        let mut out_peak = [0.0f32; NUM_CHANNELS];
        let mut in_sum_sq = [0.0f32; NUM_CHANNELS];
        let mut out_sum_sq = [0.0f32; NUM_CHANNELS];

        for i in 0..frames {
            // Read all 8 samples first so in-place processing (in_ptrs == out_ptrs) is safe.
            let l = *in_ptrs[CH_L].add(i);
            let r = *in_ptrs[CH_R].add(i);
            let c = *in_ptrs[CH_C].add(i);
            let lfe = *in_ptrs[CH_LFE].add(i);
            let rl = *in_ptrs[CH_RL].add(i);
            let rr = *in_ptrs[CH_RR].add(i);
            let sl = *in_ptrs[CH_SL].add(i);
            let sr = *in_ptrs[CH_SR].add(i);

            *out_ptrs[CH_L].add(i) = l;
            *out_ptrs[CH_R].add(i) = r;
            *out_ptrs[CH_C].add(i) = c;
            *out_ptrs[CH_LFE].add(i) = lfe;

            let (out_rl, out_rr, out_sl, out_sr) =
                state.step_sample(l, r, c, lfe, rl, rr, sl, sr);

            *out_ptrs[CH_RL].add(i) = out_rl;
            *out_ptrs[CH_RR].add(i) = out_rr;
            *out_ptrs[CH_SL].add(i) = out_sl;
            *out_ptrs[CH_SR].add(i) = out_sr;

            if track_meters {
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_L, l);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_R, r);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_C, c);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_LFE, lfe);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RL, rl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RR, rr);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SL, sl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SR, sr);

                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_L, l);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_R, r);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_C, c);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_LFE, lfe);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_RL, out_rl);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_RR, out_rr);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_SL, out_sl);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_SR, out_sr);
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
        let track_meters = state.shm.is_some();
        let mut in_peak = [0.0f32; NUM_CHANNELS];
        let mut out_peak = [0.0f32; NUM_CHANNELS];
        let mut in_sum_sq = [0.0f32; NUM_CHANNELS];
        let mut out_sum_sq = [0.0f32; NUM_CHANNELS];

        for i in 0..frames {
            let l = *in_ptrs[CH_L].add(i);
            let r = *in_ptrs[CH_R].add(i);
            let c = *in_ptrs[CH_C].add(i);
            let lfe = *in_ptrs[CH_LFE].add(i);
            let rl = *in_ptrs[CH_RL].add(i);
            let rr = *in_ptrs[CH_RR].add(i);
            let sl = *in_ptrs[CH_SL].add(i);
            let sr = *in_ptrs[CH_SR].add(i);

            *out_ptrs[CH_L].add(i) += l;
            *out_ptrs[CH_R].add(i) += r;
            *out_ptrs[CH_C].add(i) += c;
            *out_ptrs[CH_LFE].add(i) += lfe;

            let (out_rl, out_rr, out_sl, out_sr) =
                state.step_sample(l, r, c, lfe, rl, rr, sl, sr);

            *out_ptrs[CH_RL].add(i) += out_rl;
            *out_ptrs[CH_RR].add(i) += out_rr;
            *out_ptrs[CH_SL].add(i) += out_sl;
            *out_ptrs[CH_SR].add(i) += out_sr;

            if track_meters {
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_L, l);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_R, r);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_C, c);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_LFE, lfe);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RL, rl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_RR, rr);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SL, sl);
                accumulate_meter(&mut in_peak, &mut in_sum_sq, CH_SR, sr);

                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_L, l);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_R, r);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_C, c);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_LFE, lfe);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_RL, out_rl);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_RR, out_rr);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_SL, out_sl);
                accumulate_meter(&mut out_peak, &mut out_sum_sq, CH_SR, out_sr);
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
    let state = Box::new(SmartRouterState::new(DEFAULT_SAMPLE_RATE, cfg, shm));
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
        let out = run_block(&mut s, 2_000, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.3, -0.2]);
        assert!(s.latched_71);
        assert_eq!(out, [0.0, 0.0, 0.3, -0.2]);
    }

    #[test]
    fn native_71_latch_holds_during_side_dropout() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_block(&mut s, 600, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.2, 0.2]);
        assert!(s.latched_71);
        let out = run_block(&mut s, 48_000 * 3, [0.0, 0.0, 0.1, 0.0, 0.4, -0.4, 0.0, 0.0]);
        assert!(s.latched_71);
        assert_eq!(out, [0.4, -0.4, 0.0, 0.0]);
    }

    #[test]
    fn unlatches_after_silence_and_redirects_again() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        run_block(&mut s, 1_500, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.3, 0.3]);
        assert!(s.latched_71);
        run_block(&mut s, (48_000.0 * 2.6) as usize, [0.0; 8]);
        assert!(!s.latched_71);
        let out = run_block(&mut s, 2_000, [0.0, 0.0, 0.0, 0.0, 0.6, -0.6, 0.0, 0.0]);
        assert_eq!(out, [0.0, 0.0, 0.6, -0.6]);
    }

    #[test]
    fn stereo_20_is_bit_transparent() {
        let effect = VSTPluginMain(None);
        assert!(!effect.is_null());
        unsafe {
            let l = [0.25f32, -0.75, 0.1234567];
            let r = [-0.5f32, 0.5, -0.9876543];
            let z = [0.0f32; 3];
            let mut ol = [0.0f32; 3];
            let mut or_ = [0.0f32; 3];
            let mut oc = [0.0f32; 3];
            let mut olfe = [0.0f32; 3];
            let mut orl = [0.0f32; 3];
            let mut orr = [0.0f32; 3];
            let mut osl = [0.0f32; 3];
            let mut osr = [0.0f32; 3];
            let ins: [*const f32; 8] = [
                l.as_ptr(),
                r.as_ptr(),
                z.as_ptr(),
                z.as_ptr(),
                z.as_ptr(),
                z.as_ptr(),
                z.as_ptr(),
                z.as_ptr(),
            ];
            let outs: [*mut f32; 8] = [
                ol.as_mut_ptr(),
                or_.as_mut_ptr(),
                oc.as_mut_ptr(),
                olfe.as_mut_ptr(),
                orl.as_mut_ptr(),
                orr.as_mut_ptr(),
                osl.as_mut_ptr(),
                osr.as_mut_ptr(),
            ];
            ((*effect).process_replacing.unwrap())(effect, ins.as_ptr(), outs.as_ptr(), 3);
            assert_eq!(ol, l);
            assert_eq!(or_, r);
            assert_eq!(oc, [0.0; 3]);
            assert_eq!(olfe, [0.0; 3]);
            assert_eq!(orl, [0.0; 3]);
            assert_eq!(orr, [0.0; 3]);
            assert_eq!(osl, [0.0; 3]);
            assert_eq!(osr, [0.0; 3]);
            ((*effect).dispatcher.unwrap())(effect, EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        }
    }

    #[test]
    fn force_71_native_passthrough() {
        let cfg = PersistedConfig {
            mode: ControlMode::Force71Native,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
        };
        let mut s = SmartRouterState::new(48_000.0, cfg, None);
        let out = run_block(&mut s, 500, [0.0, 0.0, 0.0, 0.0, 0.5, -0.5, 0.0, 0.0]);
        assert_eq!(out, [0.5, -0.5, 0.0, 0.0]);
    }

    #[test]
    fn force_51_to_side_redirects_even_with_side_active() {
        let cfg = PersistedConfig {
            mode: ControlMode::Force51ToSide,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
        };
        let mut s = SmartRouterState::new(48_000.0, cfg, None);
        let out = run_block(&mut s, 500, [0.0, 0.0, 0.0, 0.0, 0.4, -0.3, 0.2, 0.1]);
        assert!(!s.latched_71);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 0.0);
        assert!((out[2] - 0.6).abs() < 1e-6);
        assert!((out[3] - (-0.2)).abs() < 1e-6);
    }

    #[test]
    fn bypass_is_bit_transparent() {
        let cfg = PersistedConfig {
            mode: ControlMode::Bypass,
            unlatch_silence_ms: 2500,
            threshold_db_x10: -720,
        };
        let mut s = SmartRouterState::new(48_000.0, cfg, None);
        let out = run_block(&mut s, 256, [0.1, 0.2, 0.3, 0.4, 0.3333333, -0.4444444, 0.5555555, -0.6666667]);
        assert_eq!(out, [0.3333333, -0.4444444, 0.5555555, -0.6666667]);
    }

    #[test]
    fn dynamic_unlatch_silence_ms_applies() {
        let name = format!("Local\\JA_XFi_VST_Unlatch_{}", std::process::id());
        let cfg = PersistedConfig::default();
        let host = ShmHost::create_named_for_test(&name, &cfg).expect("create test shm");
        let client = ShmClient::open_named_for_test(&name).expect("open test shm");
        let mut s = SmartRouterState::new(48_000.0, cfg, Some(host));

        // Shorten unlatch to 500 ms via SHM control
        client.state().apply_control(ControlMode::Auto, 500, -720);
        s.sync_control_from_shm();
        assert_eq!(s.unlatch_ms, 500);
        assert_eq!(s.silence_limit_samples, 24_000);

        run_block(&mut s, 600, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.4, 0.4]);
        assert!(s.latched_71);
        run_block(&mut s, 23_999, [0.0; 8]);
        assert!(s.latched_71);
        run_block(&mut s, 1, [0.0; 8]);
        assert!(!s.latched_71);
    }

    #[test]
    fn short_side_glitch_does_not_false_latch() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        // 100-sample (~2 ms) click/glitch on SL/SR must not latch 7.1
        run_block(&mut s, 100, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.4, 0.4]);
        assert!(!s.latched_71);
        run_block(&mut s, 200, [0.0; 8]);
        assert!(!s.latched_71);
        assert_eq!(s.side_attack_samples, 0);
    }

    #[test]
    fn sine_wave_on_side_latches_despite_zero_crossings() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        let two_pi = core::f32::consts::TAU;
        // 440 Hz low-level sine (amp 0.01) for 20 ms (960 samples) crosses zero repeatedly
        for i in 0..960 {
            let v = 0.01 * (two_pi * 440.0 * (i as f32) / 48_000.0).sin();
            s.step_sample(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, v, v);
        }
        assert!(s.latched_71);
    }

    #[test]
    fn stereo_20_background_unlatches_71_after_stereo_timeout() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        // Latch 7.1
        run_block(&mut s, 600, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.3, 0.3]);
        assert!(s.latched_71);
        // 4.0 seconds of stereo 2.0 only -> still latched (timeout is 5.0s)
        run_block(&mut s, 48_000 * 4, [0.25, -0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(s.latched_71);
        // Additional 1.1 seconds (total 5.1s stereo only) -> unlatched!
        run_block(&mut s, (48_000.0 * 1.1) as usize, [0.25, -0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(!s.latched_71);
        // Legacy 5.1 back arrives -> redirects RL/RR to SL/SR again after 20 ms fade
        let out = run_block(&mut s, 2_000, [0.0, 0.0, 0.0, 0.0, 0.5, -0.5, 0.0, 0.0]);
        assert_eq!(out, [0.0, 0.0, 0.5, -0.5]);
    }

    #[test]
    fn mode_switch_crossfades_click_free() {
        let mut s = SmartRouterState::new_standalone(48_000.0);
        assert_eq!(s.redirect_mix, 1.0);
        s.mode = ControlMode::Force71Native;
        let first = s.step_sample(0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0);
        // Should be strictly between 0 and 1 (smooth ramp, not a hard jump)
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
        let mut s = SmartRouterState::new(48_000.0, cfg, Some(host));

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
