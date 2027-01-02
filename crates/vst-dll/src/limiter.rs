//! Keeps the upmixed sound below full scale. CMSS-3D raises sound that is equal on both
//! sides by up to 8 dB in the center, which would clip on loud music.

use xfi_shared_ipc::NUM_CHANNELS;

const CEILING: f32 = 0.98;
const LOOKAHEAD: usize = 64;
const RELEASE_SECS: f32 = 0.150;

/// One gain for all channels, so the sound image stays in place.
pub struct Limiter {
    delay: [[f32; NUM_CHANNELS]; LOOKAHEAD],
    /// Gain each delayed frame may have at most, already slowed on the way up.
    allowed: [f32; LOOKAHEAD],
    /// Lowest `allowed` of the window ending at each frame.
    held: [f32; LOOKAHEAD],
    position: usize,
    released: f32,
    release_step: f32,
    /// Frames until the whole window is at unity again.
    busy: usize,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            delay: [[0.0; NUM_CHANNELS]; LOOKAHEAD],
            allowed: [1.0; LOOKAHEAD],
            held: [1.0; LOOKAHEAD],
            position: 0,
            released: 1.0,
            release_step: 1.0 - (-1.0 / (sample_rate * RELEASE_SECS)).exp(),
            busy: 0,
        }
    }

    /// Delays the frame by `LOOKAHEAD - 1` samples and lowers it if needed. The gain is the
    /// average of windowed minimums, so it moves smoothly and never lets a peak through.
    #[inline]
    pub fn step(&mut self, frame: &mut [f32; NUM_CHANNELS]) {
        let peak = frame.iter().fold(0.0f32, |max, s| max.max(s.abs()));
        let needed = if peak > CEILING { CEILING / peak } else { 1.0 };
        self.released = needed.min(self.released + (1.0 - self.released) * self.release_step);
        if self.released > 0.9999 {
            self.released = needed;
        }

        let now = self.position;
        self.position = (now + 1) % LOOKAHEAD;
        self.delay[now] = *frame;
        self.allowed[now] = self.released;
        if self.released < 1.0 {
            self.busy = LOOKAHEAD * 2;
        }
        *frame = self.delay[self.position];
        if self.busy == 0 {
            return;
        }
        self.busy -= 1;
        self.held[now] = self.allowed.iter().copied().fold(1.0, f32::min);
        let gain = self.held.iter().sum::<f32>() / LOOKAHEAD as f32;
        for sample in frame.iter_mut() {
            *sample *= gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(input: impl Iterator<Item = f32>) -> Vec<f32> {
        let mut limiter = Limiter::new(48_000.0);
        input
            .map(|sample| {
                let mut frame = [0.0; NUM_CHANNELS];
                frame[2] = sample;
                limiter.step(&mut frame);
                frame[2]
            })
            .collect()
    }

    #[test]
    fn sound_below_the_ceiling_is_only_delayed() {
        let input: Vec<f32> = (0..5000).map(|i| 0.97 * (i as f32 * 0.1).sin()).collect();
        let output = run(input.iter().copied());
        assert_eq!(output[LOOKAHEAD - 1..], input[..5000 - (LOOKAHEAD - 1)]);
    }

    #[test]
    fn no_peak_gets_through_and_the_level_returns() {
        // Bursts of every length, silence between, then a quiet tone.
        let input = (0..200_000usize).map(|i| {
            let loud = (i / 700) % 3 == 0 && i < 100_000;
            let tone = (i as f32 * (0.01 + (i / 9000) as f32 * 0.07)).sin();
            tone * if loud { 2.6 } else { 0.5 }
        });
        let output = run(input);
        let max = output.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(max <= CEILING + 1.0e-4, "peak {max}");
        let late = output[190_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((late - 0.5).abs() < 0.001, "late level {late}");
    }
}
