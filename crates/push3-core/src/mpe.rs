//! Push 3 multi-voice MPE channel-to-pad expression tracker (`REQ-LIB-021`).
//!
//! Push 3 allocates dynamic MPE member channels (`2..=16`) per held pad and transmits initial
//! Y-slide (`CC 74`) and Z-pressure resets *immediately before* the `NoteOn` packet.
//! [`MpeTracker`] absorbs that ordering automatically so callers always receive clean,
//! pad-addressed `(x_bend, y_slide, z_pressure)` state.

use crate::controls::{PadCoord, Push3Event};

/// Live per-voice expressive state for an active MPE pad (`channel: 2..=16`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MpeVoice {
    /// Physical pad coordinate owning this MPE voice.
    pub pad: PadCoord,
    /// 1-based MIDI member channel (`2..=16`).
    pub channel: u8,
    /// Normalized attack velocity (`0.0..=1.0`).
    pub velocity: f32,
    /// Normalized horizontal X pitch bend (`-1.0..=+1.0`).
    pub x_bend: f32,
    /// Normalized vertical Y slide (`0.0..=1.0`, from `CC 74`).
    pub y_slide: f32,
    /// Normalized Z pressure (`0.0..=1.0`, from Channel Pressure).
    pub z_pressure: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct PendingChannelState {
    x_bend: f32,
    y_slide: f32,
    z_pressure: f32,
}

/// Tracks up to 15 simultaneous Push 3 MPE member channels (`2..=16`) and correlates per-channel
/// X/Y/Z expression streams back to their physical [`PadCoord`].
#[derive(Debug, Clone)]
pub struct MpeTracker {
    /// Indexed by `channel - 2` (`0..15` for channels `2..=16`).
    voices: [Option<MpeVoice>; 15],
    /// Pre-NoteOn expression values latched per channel before `PadPress` arrives.
    pending: [PendingChannelState; 15],
}

impl Default for MpeTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl MpeTracker {
    /// Creates an empty MPE tracker with zero active voices.
    pub fn new() -> Self {
        Self {
            voices: [None; 15],
            pending: [PendingChannelState::default(); 15],
        }
    }

    #[inline]
    fn slot(channel: u8) -> Option<usize> {
        if (2..=16).contains(&channel) {
            Some(usize::from(channel - 2))
        } else {
            None
        }
    }

    /// Updates internal MPE state from a [`Push3Event`] and returns the updated [`MpeVoice`]
    /// if the event affected an active MPE member channel (`2..=16`).
    pub fn handle_event(&mut self, event: &Push3Event) -> Option<MpeVoice> {
        match *event {
            Push3Event::PadPress {
                pad,
                velocity,
                channel,
            } => {
                let idx = Self::slot(channel)?;
                let pre = self.pending[idx];
                let voice = MpeVoice {
                    pad,
                    channel,
                    velocity,
                    x_bend: pre.x_bend,
                    y_slide: pre.y_slide,
                    z_pressure: pre.z_pressure,
                };
                self.voices[idx] = Some(voice);
                Some(voice)
            }
            Push3Event::PadRelease { channel, .. } => {
                let idx = Self::slot(channel)?;
                self.pending[idx] = PendingChannelState::default();
                self.voices[idx].take()
            }
            Push3Event::MpePitchBend {
                channel,
                normalized,
                ..
            } => {
                let idx = Self::slot(channel)?;
                self.pending[idx].x_bend = normalized;
                if let Some(ref mut v) = self.voices[idx] {
                    v.x_bend = normalized;
                    return Some(*v);
                }
                None
            }
            Push3Event::MpeSlide {
                channel,
                normalized,
                ..
            } => {
                let idx = Self::slot(channel)?;
                self.pending[idx].y_slide = normalized;
                if let Some(ref mut v) = self.voices[idx] {
                    v.y_slide = normalized;
                    return Some(*v);
                }
                None
            }
            Push3Event::MpePressure {
                channel,
                normalized,
                ..
            } => {
                let idx = Self::slot(channel)?;
                self.pending[idx].z_pressure = normalized;
                if let Some(ref mut v) = self.voices[idx] {
                    v.z_pressure = normalized;
                    return Some(*v);
                }
                None
            }
            _ => None,
        }
    }

    /// Returns the currently active MPE voice on the given member channel (`2..=16`).
    pub fn voice_by_channel(&self, channel: u8) -> Option<MpeVoice> {
        self.voices[Self::slot(channel)?]
    }

    /// Returns the currently active MPE voice for a specific physical pad, if held.
    pub fn voice_by_pad(&self, pad: PadCoord) -> Option<MpeVoice> {
        self.voices.iter().flatten().copied().find(|v| v.pad == pad)
    }

    /// Iterates over all currently held MPE voices.
    pub fn active_voices(&self) -> impl Iterator<Item = MpeVoice> + '_ {
        self.voices.iter().flatten().copied()
    }

    /// Clears all active and pending voices (e.g., on disconnect or mode switch).
    pub fn reset(&mut self) {
        self.voices = [None; 15];
        self.pending = [PendingChannelState::default(); 15];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::decode_midi_event;

    #[test]
    fn latches_pre_note_on_slide_and_tracks_multi_pad_mpe() {
        let mut tracker = MpeTracker::new();
        let pad0 = PadCoord::new(0, 0).unwrap();
        let pad1 = PadCoord::new(0, 1).unwrap();

        // Real Push 3 sequence: Z=0, Y=78, then NoteOn on ch 3
        assert!(
            tracker
                .handle_event(&decode_midi_event(&[0xD2, 0x00]).unwrap())
                .is_none()
        );
        assert!(
            tracker
                .handle_event(&decode_midi_event(&[0xB2, 74, 78]).unwrap())
                .is_none()
        );
        let v0 = tracker
            .handle_event(&decode_midi_event(&[0x92, 36, 100]).unwrap())
            .unwrap();
        assert_eq!(v0.pad, pad0);
        assert_eq!(v0.channel, 3);
        assert!((v0.y_slide - 78.0 / 127.0).abs() < 1e-4);

        // Second pad on ch 4 simultaneously
        let v1 = tracker
            .handle_event(&decode_midi_event(&[0x93, 37, 80]).unwrap())
            .unwrap();
        assert_eq!(v1.pad, pad1);
        assert_eq!(tracker.active_voices().count(), 2);

        // Live pressure + pitch bend on ch 3 updates pad0 only
        let updated = tracker
            .handle_event(&decode_midi_event(&[0xD2, 127]).unwrap())
            .unwrap();
        assert_eq!(updated.pad, pad0);
        assert!((updated.z_pressure - 1.0).abs() < 1e-5);
        assert!((tracker.voice_by_pad(pad1).unwrap().z_pressure).abs() < 1e-5);

        // Release pad0 -> only pad1 remains active
        tracker.handle_event(&decode_midi_event(&[0x82, 36, 64]).unwrap());
        assert!(tracker.voice_by_channel(3).is_none());
        assert_eq!(tracker.active_voices().count(), 1);

        tracker.reset();
        assert_eq!(tracker.active_voices().count(), 0);
    }
}
