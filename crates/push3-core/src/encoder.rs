//! Configurable rotary encoder ballistics (sensitivity presets, `Shift` fine mode, velocity
//! acceleration, and discrete stepped detent accumulation) for Ableton Push 3 encoders.
//!
//! Designed to be shared across all `libpush3` consumers (custom DAW bridges, audio plugins,
//! standalone synth controllers) so every Push 3 rotary encoder feels responsive and consistent.

use std::time::{Duration, Instant};

use crate::controls::Push3Encoder;

/// Total number of encoder slots tracked by [`EncoderBank`] (`Main(0..8)`, `Master`, `Tempo`).
pub const ENCODER_SLOT_COUNT: usize = 10;

/// Global rotary encoder resolution preset (detents required for a full `0.0..=1.0` linear sweep).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EncoderSensitivity {
    /// Fast coarse sweep (`64` detents full range).
    Coarse,
    /// Balanced default sweep (`128` detents full range — Ableton-like feel).
    Medium,
    /// High-precision sweep (`256` detents full range).
    Fine,
    /// Custom steps per full sweep (clamped to `>= 8.0`).
    Custom(f32),
}

impl EncoderSensitivity {
    /// Returns the number of base detents required to traverse `0.0..=1.0` linearly.
    pub const fn steps_per_sweep(self) -> f32 {
        match self {
            Self::Coarse => 64.0,
            Self::Medium => 128.0,
            Self::Fine => 256.0,
            Self::Custom(steps) => {
                if steps < 8.0 {
                    8.0
                } else {
                    steps
                }
            }
        }
    }

    /// Cycles through the three standard presets (`Coarse -> Medium -> Fine -> Coarse`).
    #[must_use]
    pub const fn next_preset(self) -> Self {
        match self {
            Self::Coarse => Self::Medium,
            Self::Medium => Self::Fine,
            Self::Fine | Self::Custom(_) => Self::Coarse,
        }
    }

    /// Short uppercase label suitable for Push 3's 8-column LCD footer.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Coarse => "COARSE",
            Self::Medium => "MED",
            Self::Fine => "FINE",
            Self::Custom(_) => "CUSTOM",
        }
    }
}

/// Tuning parameters for [`EncoderBank`] continuous & discrete ballistics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncoderConfig {
    /// Base sensitivity preset (`Medium` = `128` steps/sweep by default).
    pub sensitivity: EncoderSensitivity,
    /// Resolution divisor when `Shift` / Fine mode is active (default: `10.0` = 10x finer).
    pub fine_divisor: f32,
    /// Velocity acceleration strength (`0.0` = strictly linear, `0.0..=1.0` = smooth fast-spin boost).
    pub acceleration: f32,
    /// Number of raw detents required to step a discrete/quantized switch parameter (default: `2`).
    pub stepped_detents_per_step: u8,
}

impl Default for EncoderConfig {
    fn default() -> Self {
        Self {
            sensitivity: EncoderSensitivity::Medium,
            fine_divisor: 10.0,
            acceleration: 0.35,
            stepped_detents_per_step: 2,
        }
    }
}

/// Maps a [`Push3Encoder`] to its deterministic `0..10` slot index inside [`EncoderBank`].
pub const fn encoder_slot(encoder: Push3Encoder) -> usize {
    match encoder {
        Push3Encoder::Main(i) => (i as usize) % 8,
        Push3Encoder::Master => 8,
        Push3Encoder::Tempo => 9,
    }
}

/// Stateful per-encoder ballistics processor handling continuous sweeps, `Shift` fine mode,
/// velocity acceleration, and discrete switch detent accumulation.
///
/// # Example
/// ```
/// use std::time::Duration;
/// use push3_core::{EncoderBank, EncoderConfig, Push3Encoder};
///
/// let mut bank = EncoderBank::new(EncoderConfig::default());
/// // Normal slow turn (+1 detent at Medium 128 steps/sweep):
/// let v1 = bank.apply_continuous_with_dt(Push3Encoder::Main(0), 0.5, 1, false, Duration::from_millis(80));
/// assert!((v1 - (0.5 + 1.0 / 128.0)).abs() < 1e-5);
///
/// // Fine mode (Shift held): 10x finer precision, zero acceleration
/// let v2 = bank.apply_continuous_with_dt(Push3Encoder::Main(0), 0.5, 1, true, Duration::from_millis(5));
/// assert!((v2 - (0.5 + 1.0 / 1280.0)).abs() < 1e-5);
/// ```
#[derive(Debug, Clone)]
pub struct EncoderBank {
    config: EncoderConfig,
    last_turn: [Option<Instant>; ENCODER_SLOT_COUNT],
    stepped_accum: [i16; ENCODER_SLOT_COUNT],
}

impl Default for EncoderBank {
    fn default() -> Self {
        Self::new(EncoderConfig::default())
    }
}

impl EncoderBank {
    /// Creates a new [`EncoderBank`] with the given [`EncoderConfig`].
    pub const fn new(config: EncoderConfig) -> Self {
        Self {
            config,
            last_turn: [None; ENCODER_SLOT_COUNT],
            stepped_accum: [0; ENCODER_SLOT_COUNT],
        }
    }

    /// Returns the active [`EncoderConfig`].
    pub const fn config(&self) -> EncoderConfig {
        self.config
    }

    /// Mutable access to update sensitivity, fine divisor, or acceleration at runtime.
    pub const fn config_mut(&mut self) -> &mut EncoderConfig {
        &mut self.config
    }

    /// Clears per-encoder timing history and discrete detent accumulators (e.g. on page/bank switch).
    pub fn reset(&mut self) {
        self.last_turn = [None; ENCODER_SLOT_COUNT];
        self.stepped_accum = [0; ENCODER_SLOT_COUNT];
    }

    /// Applies a relative encoder turn to a normalized `0.0..=1.0` continuous parameter using wall-clock timing.
    pub fn apply_continuous(
        &mut self,
        encoder: Push3Encoder,
        current_norm: f32,
        delta: i8,
        fine_held: bool,
    ) -> f32 {
        let slot = encoder_slot(encoder);
        let now = Instant::now();
        let dt = self.last_turn[slot].map_or(Duration::from_millis(100), |prev| {
            now.saturating_duration_since(prev)
        });
        self.last_turn[slot] = Some(now);
        self.apply_continuous_with_dt(encoder, current_norm, delta, fine_held, dt)
    }

    /// Deterministic version of [`Self::apply_continuous`] accepting an explicit inter-detent `dt`.
    pub fn apply_continuous_with_dt(
        &self,
        _encoder: Push3Encoder,
        current_norm: f32,
        delta: i8,
        fine_held: bool,
        dt: Duration,
    ) -> f32 {
        if delta == 0 {
            return current_norm.clamp(0.0, 1.0);
        }

        let base_step = 1.0 / self.config.sensitivity.steps_per_sweep();
        let raw_delta = f32::from(delta);

        let scaled = if fine_held {
            let div = self.config.fine_divisor.max(1.0);
            (raw_delta * base_step) / div
        } else {
            let accel = self.config.acceleration.clamp(0.0, 1.0);
            let boost = if accel > 0.0 {
                // Slow turns (dt >= 60ms & |delta| == 1) stay strictly 1.0x linear;
                // fast spins (shorter dt or larger hardware delta) ramp smoothly up to ~(1 + 3*accel)x.
                let dt_ms = (dt.as_secs_f32() * 1000.0).clamp(4.0, 80.0);
                let time_factor = ((60.0 - dt_ms) / 56.0).clamp(0.0, 1.0);
                let mag_factor = ((f32::from(delta.unsigned_abs()) - 1.0) / 4.0).clamp(0.0, 1.0);
                let speed = time_factor.max(mag_factor);
                1.0 + accel * 3.0 * speed * speed
            } else {
                1.0
            };
            raw_delta * base_step * boost
        };

        (current_norm + scaled).clamp(0.0, 1.0)
    }

    /// Applies a relative encoder turn to a discrete/stepped parameter (`0..=max_index`),
    /// requiring [`EncoderConfig::stepped_detents_per_step`] detents per index change so switches
    /// never overshoot on accidental brush-turns.
    pub fn apply_discrete(
        &mut self,
        encoder: Push3Encoder,
        current_index: usize,
        max_index: usize,
        delta: i8,
    ) -> usize {
        let slot = encoder_slot(encoder);
        let threshold = i16::from(self.config.stepped_detents_per_step.max(1));
        self.stepped_accum[slot] = self.stepped_accum[slot].saturating_add(i16::from(delta));

        let mut idx = current_index.min(max_index);
        while self.stepped_accum[slot] >= threshold {
            self.stepped_accum[slot] -= threshold;
            idx = (idx + 1).min(max_index);
        }
        while self.stepped_accum[slot] <= -threshold {
            self.stepped_accum[slot] += threshold;
            idx = idx.saturating_sub(1);
        }
        idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sensitivity_presets_and_fine_mode_match_exact_step_sizes() {
        let mut bank = EncoderBank::new(EncoderConfig {
            sensitivity: EncoderSensitivity::Medium,
            fine_divisor: 10.0,
            acceleration: 0.35,
            stepped_detents_per_step: 2,
        });

        let slow = Duration::from_millis(80);
        // Slow turn: exact 1/128 step
        let v = bank.apply_continuous_with_dt(Push3Encoder::Main(0), 0.5, 1, false, slow);
        assert!((v - (0.5 + 1.0 / 128.0)).abs() < 1e-6);

        // Shift Fine mode: exact 1/1280 step even if spun rapidly
        let fast = Duration::from_millis(5);
        let v_fine = bank.apply_continuous_with_dt(Push3Encoder::Main(0), 0.5, 1, true, fast);
        assert!((v_fine - (0.5 + 1.0 / 1280.0)).abs() < 1e-6);

        // Preset cycling
        bank.config_mut().sensitivity = bank.config().sensitivity.next_preset();
        assert_eq!(bank.config().sensitivity, EncoderSensitivity::Fine);
        assert_eq!(bank.config().sensitivity.steps_per_sweep(), 256.0);
        assert_eq!(
            bank.config().sensitivity.next_preset(),
            EncoderSensitivity::Coarse
        );
    }

    #[test]
    fn fast_spin_accelerates_more_than_slow_turn_when_enabled() {
        let bank = EncoderBank::new(EncoderConfig {
            acceleration: 0.5,
            ..EncoderConfig::default()
        });
        let slow_v = bank.apply_continuous_with_dt(
            Push3Encoder::Main(2),
            0.2,
            1,
            false,
            Duration::from_millis(75),
        );
        let fast_v = bank.apply_continuous_with_dt(
            Push3Encoder::Main(2),
            0.2,
            1,
            false,
            Duration::from_millis(8),
        );
        assert!(
            fast_v > slow_v,
            "fast spin ({fast_v}) should move further than slow ({slow_v})"
        );

        // Linear mode (acceleration = 0.0) ignores speed
        let linear_bank = EncoderBank::new(EncoderConfig {
            acceleration: 0.0,
            ..EncoderConfig::default()
        });
        let lin_slow = linear_bank.apply_continuous_with_dt(
            Push3Encoder::Main(2),
            0.2,
            1,
            false,
            Duration::from_millis(75),
        );
        let lin_fast = linear_bank.apply_continuous_with_dt(
            Push3Encoder::Main(2),
            0.2,
            1,
            false,
            Duration::from_millis(8),
        );
        assert!((lin_slow - lin_fast).abs() < 1e-6);
    }

    #[test]
    fn discrete_stepped_mode_accumulates_detents_without_overshoot() {
        let mut bank = EncoderBank::new(EncoderConfig {
            stepped_detents_per_step: 2,
            ..EncoderConfig::default()
        });
        let enc = Push3Encoder::Main(3);
        assert_eq!(bank.apply_discrete(enc, 0, 5, 1), 0); // 1/2 detent accumulated
        assert_eq!(bank.apply_discrete(enc, 0, 5, 1), 1); // 2/2 -> advances to 1
        assert_eq!(bank.apply_discrete(enc, 1, 5, 4), 3); // 4 detents -> +2 steps
        assert_eq!(bank.apply_discrete(enc, 3, 5, 10), 5); // clamps cleanly at max_index=5
        assert_eq!(bank.apply_discrete(enc, 5, 5, -2), 4);
        bank.reset();
        assert_eq!(bank.apply_discrete(enc, 4, 5, -1), 4); // clean after reset
    }

    proptest! {
        #[test]
        fn prop_continuous_always_stays_clamped_in_unit_interval(
            start in -0.5f32..1.5f32,
            delta in -64i8..=63i8,
            fine in any::<bool>(),
            dt_ms in 0u64..500u64,
        ) {
            let bank = EncoderBank::default();
            let out = bank.apply_continuous_with_dt(
                Push3Encoder::Main(0),
                start,
                delta,
                fine,
                Duration::from_millis(dt_ms),
            );
            prop_assert!((0.0..=1.0).contains(&out));
        }
    }
}
