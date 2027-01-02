//! Decides when the input is a 2.0 source and blends its upmixed sound in and out.

use xfi_shared_ipc::NUM_CHANNELS;

use crate::limiter::Limiter;
use crate::upmix_loader::UpmixLoader;

/// Largest number of frames handled at once, 10 ms at 48 kHz.
pub const MAX_BLOCK: usize = 480;

pub type UpmixBlock = [[f32; NUM_CHANNELS]; MAX_BLOCK];

/// Turns two channels into eight. Called from the audio callback.
pub trait StereoUpmixer: Send {
    /// `left` and `right` have the same length, at most `MAX_BLOCK`.
    fn process(&mut self, left: &[f32], right: &[f32], out: &mut UpmixBlock);
}

const FRONTS: usize = 2;

// Music that starts on FL/FR alone is upmixed after this long. 180 minutes sampled from
// twelve 5.1 films never had more than 0.7 s in which the other six channels were exactly 0.
const ENGAGE_SECS: f64 = 1.0;
// Sound in the other channels this long while music plays means a new source. Shorter, it
// is a notification: Windows spreads those over all speakers itself.
const DISENGAGE_SECS: f64 = 3.0;
// The count for it starts over after this much pure 2.0 sound.
const OTHERS_FORGET_SECS: f64 = 0.5;
// After this much silence, sound in the other channels is a new film at once.
const PAUSE_SECS: f64 = 0.2;
const FADE_SECS: f32 = 0.060;

/// What one block holds, as far as the decision needs it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Content {
    Silence,
    /// Fronts heard, every other channel exactly 0.
    FrontsOnly,
    /// Something in the other channels, however quiet.
    Others,
}

/// Remembers over time whether the source is 2.0.
#[derive(Clone, Copy, Default)]
struct StereoDetector {
    fronts_secs: f64,
    others_secs: f64,
    silence_secs: f64,
    is_stereo: bool,
}

impl StereoDetector {
    fn step(&mut self, content: Content, secs: f64) {
        match content {
            Content::Silence => {
                self.silence_secs += secs;
                if self.silence_secs >= PAUSE_SECS {
                    self.fronts_secs = 0.0;
                }
                return;
            }
            Content::FrontsOnly => {
                self.fronts_secs += secs;
                self.is_stereo |= self.fronts_secs >= ENGAGE_SECS;
                if self.fronts_secs >= OTHERS_FORGET_SECS {
                    self.others_secs = 0.0;
                }
            }
            Content::Others => {
                self.fronts_secs = 0.0;
                self.others_secs += secs;
                if self.others_secs >= DISENGAGE_SECS || self.silence_secs >= PAUSE_SECS {
                    self.is_stereo = false;
                }
            }
        }
        self.silence_secs = 0.0;
    }
}

/// Upmix of 2.0 sources. Until it is audible the caller's samples pass through unchanged.
pub struct StereoUpmix {
    loader: UpmixLoader,
    detector: StereoDetector,
    limiter: Limiter,
    sample_rate: f32,
    wet: Box<UpmixBlock>,
    blend: f32,
    /// Blend after each frame of the current block, 0 while the block is untouched.
    fade: [f32; MAX_BLOCK],
    is_audible: bool,
    /// The upmixer put sound into more than the fronts. It does not if the user switched
    /// CMSS-3D off in Creative's panel.
    spreads: bool,
    spread_gap_secs: f64,
}

impl StereoUpmix {
    pub fn new(loader: UpmixLoader, sample_rate: f32) -> Self {
        Self {
            loader,
            detector: StereoDetector::default(),
            limiter: Limiter::new(sample_rate),
            sample_rate,
            wet: Box::new([[0.0; NUM_CHANNELS]; MAX_BLOCK]),
            blend: 0.0,
            fade: [0.0; MAX_BLOCK],
            is_audible: false,
            spreads: false,
            spread_gap_secs: 0.0,
        }
    }

    pub fn loader(&self) -> &UpmixLoader {
        &self.loader
    }

    pub fn reset(&mut self) {
        self.detector = StereoDetector::default();
        self.limiter = Limiter::new(self.sample_rate);
        self.blend = 0.0;
        self.is_audible = false;
        self.spreads = false;
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.reset();
        }
    }

    /// Whether a 2.0 source currently reaches all speakers.
    pub fn is_spreading(&self) -> bool {
        self.is_audible && self.spreads
    }

    /// Prepares one block of at most `MAX_BLOCK` frames. Call it before writing any output,
    /// because the host may use the same buffers for both.
    pub fn prepare(
        &mut self,
        inputs: &[&[f32]; NUM_CHANNELS],
        threshold: f32,
        is_allowed: bool,
        is_wanted: bool,
    ) {
        let frames = inputs[0].len();
        self.is_audible = false;
        let wanted_rate = if is_wanted {
            self.sample_rate.round() as u32
        } else {
            0
        };
        // The old upmixer stays until its sound has faded out.
        if self.blend == 0.0 {
            self.loader.request(wanted_rate);
        }
        if self.blend == 0.0 && !(is_allowed && is_wanted) {
            self.detector = StereoDetector::default();
            return;
        }

        let block_secs = frames as f64 / f64::from(self.sample_rate);
        self.detector.step(classify(inputs, threshold), block_secs);
        let is_primed = self.detector.fronts_secs > 0.0 || self.detector.is_stereo;
        if self.blend == 0.0 && !is_primed {
            return;
        }
        let Some(upmixer) = self.loader.upmixer() else {
            // Starts counting again once it is there, so that it is fed before it is heard.
            self.detector = StereoDetector::default();
            self.blend = 0.0;
            return;
        };
        upmixer.process(inputs[0], inputs[1], &mut self.wet);
        let target = if is_allowed && is_wanted && self.detector.is_stereo {
            1.0
        } else {
            0.0
        };
        let step = 1.0 / (self.sample_rate * FADE_SECS);
        let mut spread_peak = 0.0f32;
        for (frame, fade) in self.wet.iter_mut().zip(&mut self.fade).take(frames) {
            self.limiter.step(frame);
            self.blend = if self.blend < target {
                (self.blend + step).min(target)
            } else {
                (self.blend - step).max(target)
            };
            *fade = self.blend;
            self.is_audible |= self.blend > 0.0;
            for sample in &frame[FRONTS..] {
                spread_peak = spread_peak.max(sample.abs());
            }
        }
        // Held for a while: single quiet blocks must not make the label flicker.
        if spread_peak > threshold {
            self.spreads = true;
            self.spread_gap_secs = 0.0;
        } else {
            self.spread_gap_secs += block_secs;
            self.spreads &= self.spread_gap_secs < ENGAGE_SECS;
        }
    }

    /// Blends the upmix into frame `index` of the prepared block. The fronts are replaced,
    /// because the upmixed sound contains them; anything else, such as a notification,
    /// stays and is added.
    #[inline]
    pub fn mix_into(&self, index: usize, frame: &mut [f32; NUM_CHANNELS]) {
        if !self.is_audible {
            return;
        }
        let blend = self.fade[index];
        if blend <= 0.0 {
            return;
        }
        let wet = &self.wet[index];
        for (ch, sample) in frame.iter_mut().enumerate() {
            let dry = if ch < FRONTS { 1.0 - blend } else { 1.0 };
            *sample = *sample * dry + wet[ch] * blend;
        }
    }
}

fn classify(inputs: &[&[f32]; NUM_CHANNELS], threshold: f32) -> Content {
    let has = |channel: &[f32], limit: f32| channel.iter().any(|s| s.abs() > limit);
    if inputs[FRONTS..].iter().any(|channel| has(channel, 0.0)) {
        Content::Others
    } else if inputs[..FRONTS]
        .iter()
        .any(|channel| has(channel, threshold))
    {
        Content::FrontsOnly
    } else {
        Content::Silence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;
    const THRESHOLD: f32 = 0.000_25;

    /// Fronts to the rears as well, so that a test can see where sound came from.
    struct Spreader;

    impl StereoUpmixer for Spreader {
        fn process(&mut self, left: &[f32], right: &[f32], out: &mut UpmixBlock) {
            for ((frame, l), r) in out.iter_mut().zip(left).zip(right) {
                *frame = [*l * 0.5, *r * 0.5, 0.0, 0.0, *l, *r, 0.0, 0.0];
            }
        }
    }

    struct Rig {
        upmix: StereoUpmix,
        allowed: bool,
    }

    impl Rig {
        fn new() -> Self {
            let loader = UpmixLoader::with_loaded(RATE as u32, Box::new(Spreader));
            Self {
                upmix: StereoUpmix::new(loader, RATE),
                allowed: true,
            }
        }

        /// Feeds constant frames and returns the last output frame.
        fn play(&mut self, secs: f32, frame: [f32; NUM_CHANNELS]) -> [f32; NUM_CHANNELS] {
            let mut last = frame;
            let blocks = (secs * RATE) as usize / MAX_BLOCK;
            let columns = frame.map(|s| [s; MAX_BLOCK]);
            for _ in 0..blocks {
                let inputs = core::array::from_fn(|ch| &columns[ch][..]);
                self.upmix.prepare(&inputs, THRESHOLD, self.allowed, true);
                last = frame;
                self.upmix.mix_into(MAX_BLOCK - 1, &mut last);
            }
            last
        }
    }

    const MUSIC: [f32; NUM_CHANNELS] = [0.2, 0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    const SPREAD: [f32; NUM_CHANNELS] = [0.1, 0.05, 0.0, 0.0, 0.2, 0.1, 0.0, 0.0];
    const FILM: [f32; NUM_CHANNELS] = [0.2, 0.1, 0.0, 0.0, 1.0e-6, 0.0, 0.0, 0.0];
    const SILENCE: [f32; NUM_CHANNELS] = [0.0; NUM_CHANNELS];

    #[test]
    fn music_is_spread_after_a_second_and_stays_so_over_pauses() {
        let mut rig = Rig::new();
        assert_eq!(rig.play(0.9, MUSIC), MUSIC);
        assert!(!rig.upmix.is_spreading());
        assert_eq!(rig.play(0.3, MUSIC), SPREAD);
        assert!(rig.upmix.is_spreading());
        rig.play(20.0, SILENCE);
        assert_eq!(rig.play(0.02, MUSIC), SPREAD);
    }

    #[test]
    fn a_film_is_never_touched() {
        let mut rig = Rig::new();
        for _ in 0..20 {
            assert_eq!(rig.play(0.7, MUSIC), MUSIC);
            assert_eq!(rig.play(0.05, FILM), FILM);
            assert_eq!(rig.play(0.7, MUSIC), MUSIC);
            rig.play(0.3, SILENCE);
        }
        rig.play(2.0, MUSIC);
        rig.play(1.0, SILENCE);
        // A film after a pause: gone within the fade.
        assert_eq!(rig.play(0.08, FILM), FILM);
    }

    #[test]
    fn a_notification_keeps_the_music_spread_but_a_new_source_does_not() {
        let mut rig = Rig::new();
        rig.play(2.0, MUSIC);
        let with_note = [0.2, 0.1, 0.0, 0.0, 0.3, 0.0, 0.0, 0.0];
        for _ in 0..4 {
            let out = rig.play(2.0, with_note);
            assert!((out[0] - 0.1).abs() < 1.0e-6 && (out[4] - 0.5).abs() < 1.0e-6);
            assert_eq!(rig.play(1.0, MUSIC), SPREAD);
        }
        assert_eq!(rig.play(3.2, with_note), with_note);
    }

    #[test]
    fn leaving_auto_returns_to_the_plain_sound() {
        let mut rig = Rig::new();
        assert_eq!(rig.play(2.0, MUSIC), SPREAD);
        rig.allowed = false;
        assert_eq!(rig.play(0.1, MUSIC), MUSIC);
        assert!(!rig.upmix.is_spreading());
    }
}
