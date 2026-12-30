//! A ten-band peaking equalizer built from RBJ biquad sections.
//!
//! Every band is a peaking filter with a fixed Q; the user only controls the gain
//! of each band in decibels. Coefficients are computed in `f64` for stability and
//! the filters run in transposed direct-form II.

use std::f64::consts::PI;

/// Number of equalizer bands.
pub const BAND_COUNT: usize = 10;

/// Centre frequency of every band in Hz.
pub const BAND_FREQUENCIES: [f64; BAND_COUNT] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Human readable label for each band (used by the UI).
pub fn band_label(index: usize) -> String {
    let hz = BAND_FREQUENCIES[index];
    if hz >= 1000.0 {
        format!("{:.0}k", hz / 1000.0)
    } else {
        format!("{hz:.0}")
    }
}

/// Gains (in dB) of all bands, `-12.0..=12.0` per band.
pub type BandGains = [f32; BAND_COUNT];

/// Hard limit applied to every band gain.
pub const MAX_GAIN_DB: f32 = 12.0;

/// Filter quality shared by all bands. `1.0` gives the familiar overlap of a
/// graphic equalizer where neighbouring bands intersect near -3 dB.
const BAND_Q: f64 = 1.0;

#[derive(Clone, Copy, Debug)]
struct Coefficients {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefficients {
    fn peaking(sample_rate: f64, frequency: f64, gain_db: f64, q: f64) -> Coefficients {
        let nyquist = sample_rate * 0.5;
        let frequency = frequency.min(nyquist * 0.95).max(1.0);
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * frequency / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Coefficients {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    z1: f64,
    z2: f64,
}

impl Biquad {
    #[inline]
    fn process(&mut self, c: &Coefficients, x: f64) -> f64 {
        // Transposed direct form II
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// A multichannel bank of ten peaking filters.
#[derive(Clone, Debug)]
pub struct Equalizer {
    sample_rate: f64,
    channels: usize,
    coefficients: Vec<Coefficients>,
    states: Vec<Biquad>,
    enabled: bool,
    active: bool,
}

impl Equalizer {
    /// Create a flat (all gains at 0 dB) equalizer for the given stream format.
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let coefficients = BAND_FREQUENCIES
            .iter()
            .map(|&f| Coefficients::peaking(f64::from(sample_rate), f, 0.0, BAND_Q))
            .collect();
        let states = vec![Biquad::default(); channels * BAND_COUNT];

        Self {
            sample_rate: f64::from(sample_rate),
            channels,
            coefficients,
            states,
            enabled: false,
            active: false,
        }
    }

    /// Update band gains. Gains are clamped to the supported range.
    pub fn set_gains(&mut self, gains: &BandGains) {
        for (i, &f) in BAND_FREQUENCIES.iter().enumerate() {
            let gain = f64::from(gains[i].clamp(-MAX_GAIN_DB, MAX_GAIN_DB));
            self.coefficients[i] = Coefficients::peaking(self.sample_rate, f, gain, BAND_Q);
        }
    }

    /// Enable or bypass the equalizer.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            // Clear filter memory so re-enabling starts from a clean state.
            for state in &mut self.states {
                state.reset();
            }
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Whether any band deviates from 0 dB (and the filters therefore matter).
    pub fn is_flat(&self) -> bool {
        self.coefficients.iter().all(|c| (c.b0 - 1.0).abs() < 1e-9)
    }

    /// Must be called once per frame, before processing the frame's channels.
    #[inline]
    pub fn begin_frame(&mut self) {
        self.active = self.enabled && !self.is_flat();
    }

    /// Process one sample of the given channel of the current frame.
    #[inline]
    pub fn process(&mut self, channel: usize, sample: f32) -> f32 {
        if !self.active {
            return sample;
        }
        let mut value = f64::from(sample);
        for band in 0..BAND_COUNT {
            let state = &mut self.states[band * self.channels + channel];
            value = state.process(&self.coefficients[band], value);
        }
        // Soft-limit to avoid hard clipping when boosting bass heavily.
        if value > 1.0 {
            1.0
        } else if value < -1.0 {
            -1.0
        } else {
            value as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_equalizer_is_identity() {
        let mut eq = Equalizer::new(44_100, 2);
        eq.set_enabled(true);
        for i in 0..1000 {
            eq.begin_frame();
            let input = (i as f32 / 100.0).sin() * 0.5;
            let output = eq.process(0, input);
            assert!((output - input).abs() < 1e-6);
        }
    }

    #[test]
    fn bass_boost_increases_low_frequency_energy() {
        fn energy(gain: f32) -> f64 {
            let mut eq = Equalizer::new(48_000, 1);
            let mut gains = [0.0; BAND_COUNT];
            gains[0] = gain;
            eq.set_gains(&gains);
            eq.set_enabled(true);
            let mut total = 0.0;
            for i in 0..48_000 {
                eq.begin_frame();
                let input = ((2.0 * PI * 40.0 * i as f64 / 48_000.0).sin() * 0.3) as f32;
                let output = eq.process(0, input);
                total += f64::from(output) * f64::from(output);
            }
            total
        }
        assert!(energy(6.0) > energy(0.0) * 2.5, "{} vs {}", energy(6.0), energy(0.0));
    }

    #[test]
    fn band_labels_are_compact() {
        assert_eq!(band_label(0), "31");
        assert_eq!(band_label(5), "1k");
        assert_eq!(band_label(9), "16k");
    }
}
