//! Push 3 RGB LED shadow buffer, dirty-diff engine, and palette `SysEx` builders (`REQ-LIB-022`).
//!
//! Maintaining a shadow buffer and emitting only changed pad/button LEDs avoids saturating
//! USB-MIDI bandwidth and eliminates LED flicker at 60 fps.

use crate::controls::{PadCoord, Push3Button};
use crate::sysex::build_ableton_sysex;

/// Standard 24-bit sRGB color used for programmable Push 3 LED palette entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb8 {
    /// Red channel (`0..=255`).
    pub r: u8,
    /// Green channel (`0..=255`).
    pub g: u8,
    /// Blue channel (`0..=255`).
    pub b: u8,
}

impl Rgb8 {
    /// Creates a new [`Rgb8`] color.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Push 3 hardware LED animation mode encoded in the 0-based MIDI channel nibble (`0..=15`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum LedAnimation {
    /// Steady illuminated color (MIDI channel 1 / nibble `0`).
    #[default]
    Solid = 0,
    /// One-shot transition at 1/24 beat.
    OneShot24th = 1,
    /// One-shot transition at 1/16 beat.
    OneShot16th = 2,
    /// One-shot transition at 1/8 beat.
    OneShot8th = 3,
    /// One-shot transition at 1/4 beat.
    OneShotQuarter = 4,
    /// One-shot transition at 1/2 beat.
    OneShotHalf = 5,
    /// Smooth pulse at 1/24 beat.
    Pulse24th = 6,
    /// Smooth pulse at 1/16 beat.
    Pulse16th = 7,
    /// Smooth pulse at 1/8 beat.
    Pulse8th = 8,
    /// Smooth pulse at 1/4 beat.
    PulseQuarter = 9,
    /// Smooth pulse at 1/2 beat.
    PulseHalf = 10,
    /// Hard blink at 1/24 beat.
    Blink24th = 11,
    /// Hard blink at 1/16 beat.
    Blink16th = 12,
    /// Hard blink at 1/8 beat.
    Blink8th = 13,
    /// Hard blink at 1/4 beat.
    BlinkQuarter = 14,
    /// Hard blink at 1/2 beat.
    BlinkHalf = 15,
}

/// Palette-indexed LED color and animation state for a Push 3 pad or button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LedColor {
    /// Index into Push 3's 128-entry hardware LED color palette (`0` = off, `1..=127` = lit).
    pub index: u8,
    /// Hardware animation channel (`Solid`, `Pulse*`, `Blink*`, `OneShot*`).
    pub animation: LedAnimation,
}

impl LedColor {
    /// LED off (`index = 0`).
    pub const OFF: Self = Self::solid(0);
    /// Dim gray/white (`index = 124`).
    pub const DIM_WHITE: Self = Self::solid(124);
    /// Bright white (`index = 127`).
    pub const WHITE: Self = Self::solid(127);
    /// Vibrant red (`index = 127` on mono buttons; palette `3` / `125` on RGB pads).
    pub const RED: Self = Self::solid(3);
    /// Vibrant orange (`index = 9`).
    pub const ORANGE: Self = Self::solid(9);
    /// Vibrant yellow (`index = 13`).
    pub const YELLOW: Self = Self::solid(13);
    /// Vibrant green (`index = 21`).
    pub const GREEN: Self = Self::solid(21);
    /// Vibrant cyan (`index = 33`).
    pub const CYAN: Self = Self::solid(33);
    /// Vibrant blue (`index = 45`).
    pub const BLUE: Self = Self::solid(45);
    /// Vibrant purple (`index = 53`).
    pub const PURPLE: Self = Self::solid(53);
    /// Vibrant magenta (`index = 57`).
    pub const MAGENTA: Self = Self::solid(57);

    /// Creates a steady [`LedColor`] for the given palette index (`0..=127`).
    pub const fn solid(index: u8) -> Self {
        Self {
            index: index & 0x7F,
            animation: LedAnimation::Solid,
        }
    }

    /// Creates an animated [`LedColor`].
    pub const fn animated(index: u8, animation: LedAnimation) -> Self {
        Self {
            index: index & 0x7F,
            animation,
        }
    }
}

/// Builds Push 3 `Set LED Color Palette Entry` (`Command 0x03`).
///
/// Each 8-bit color channel is split into two 7-bit MIDI bytes (`[lsb_7bit, msb_1bit]`).
pub fn set_palette_entry_sysex(entry_index: u8, rgb: Rgb8, white: u8) -> Vec<u8> {
    let payload = [
        entry_index & 0x7F,
        rgb.r & 0x7F,
        (rgb.r >> 7) & 0x01,
        rgb.g & 0x7F,
        (rgb.g >> 7) & 0x01,
        rgb.b & 0x7F,
        (rgb.b >> 7) & 0x01,
        white & 0x7F,
        (white >> 7) & 0x01,
    ];
    build_ableton_sysex(0x03, &payload)
}

/// Builds Push 3 `Reapply Color Palette` (`Command 0x05`) to commit palette edits live.
pub fn reapply_palette_sysex() -> Vec<u8> {
    build_ableton_sysex(0x05, &[])
}

/// Builds Push 3 `Set LED Brightness` (`Command 0x06`, `0..=127`).
pub fn set_led_brightness_sysex(brightness: u8) -> Vec<u8> {
    build_ableton_sysex(0x06, &[brightness & 0x7F])
}

/// Shadow buffer of all 64 Push 3 pad LEDs and 128 CC button LEDs with dirty-diffing (`REQ-LIB-022`).
///
/// # Example
/// ```
/// use push3_core::{LedColor, LedSurface, PadCoord, Push3Button};
///
/// let mut leds = LedSurface::new();
/// leds.set_pad(PadCoord::new(0, 0).unwrap(), LedColor::GREEN);
/// leds.set_button(Push3Button::Play, LedColor::WHITE);
///
/// let mut packets = Vec::new();
/// leds.drain_dirty_midi(&mut packets);
/// assert_eq!(packets.len(), 2);
///
/// // Calling drain again with no changes emits zero MIDI packets!
/// packets.clear();
/// leds.drain_dirty_midi(&mut packets);
/// assert!(packets.is_empty());
/// ```
#[derive(Debug, Clone)]
pub struct LedSurface {
    desired_pads: [LedColor; 64],
    sent_pads: [Option<LedColor>; 64],
    desired_buttons: [LedColor; 128],
    sent_buttons: [Option<LedColor>; 128],
}

impl Default for LedSurface {
    fn default() -> Self {
        Self::new()
    }
}

impl LedSurface {
    /// Creates a new LED shadow buffer initialized to all LEDs off (clean/already synced).
    pub fn new() -> Self {
        Self {
            desired_pads: [LedColor::OFF; 64],
            sent_pads: [Some(LedColor::OFF); 64],
            desired_buttons: [LedColor::OFF; 128],
            sent_buttons: [Some(LedColor::OFF); 128],
        }
    }

    /// Sets the desired color of a single pad (`row 0..=7, col 0..=7`).
    pub fn set_pad(&mut self, pad: PadCoord, color: LedColor) {
        self.desired_pads[pad.index()] = color;
    }

    /// Returns the desired color of a single pad.
    pub fn pad(&self, pad: PadCoord) -> LedColor {
        self.desired_pads[pad.index()]
    }

    /// Sets the desired color of a physical Push 3 button.
    pub fn set_button(&mut self, button: Push3Button, color: LedColor) {
        self.desired_buttons[usize::from(button.to_cc())] = color;
    }

    /// Returns the desired color of a physical Push 3 button.
    pub fn button(&self, button: Push3Button) -> LedColor {
        self.desired_buttons[usize::from(button.to_cc())]
    }

    /// Sets all 64 pads to the same color.
    pub fn fill_pads(&mut self, color: LedColor) {
        self.desired_pads.fill(color);
    }

    /// Sets all pads and all buttons to [`LedColor::OFF`].
    pub fn clear_all(&mut self) {
        self.desired_pads.fill(LedColor::OFF);
        self.desired_buttons.fill(LedColor::OFF);
    }

    /// Marks every pad and every verified Push 3 button as dirty so the next flush performs
    /// a full hardware re-sync (used immediately after connect / hotplug reconnect).
    pub fn mark_all_dirty(&mut self) {
        self.sent_pads.fill(None);
        for cc in 0..=127u8 {
            if Push3Button::from_cc(cc).is_some() {
                self.sent_buttons[usize::from(cc)] = None;
            }
        }
    }

    /// Appends 3-byte MIDI packets for **only** the pads and buttons whose desired state differs
    /// from the last flushed state, and marks them clean.
    pub fn drain_dirty_midi(&mut self, out: &mut Vec<[u8; 3]>) -> usize {
        let start_len = out.len();

        for idx in 0..64usize {
            let desired = self.desired_pads[idx];
            if self.sent_pads[idx] != Some(desired) {
                let status = 0x90 | (desired.animation as u8);
                let note = 36 + (idx as u8);
                out.push([status, note, desired.index]);
                self.sent_pads[idx] = Some(desired);
            }
        }

        for cc in 0..128usize {
            let desired = self.desired_buttons[cc];
            if self.sent_buttons[cc] != Some(desired) {
                let status = 0xB0 | (desired.animation as u8);
                out.push([status, cc as u8, desired.index]);
                self.sent_buttons[cc] = Some(desired);
            }
        }

        out.len() - start_len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_diffing_emits_only_changed_leds() {
        let mut leds = LedSurface::new();
        let p0 = PadCoord::new(0, 0).unwrap();
        let p7 = PadCoord::new(7, 7).unwrap();

        leds.set_pad(p0, LedColor::RED);
        leds.set_pad(p7, LedColor::animated(21, LedAnimation::PulseQuarter));
        leds.set_button(Push3Button::Play, LedColor::WHITE);

        let mut packets = Vec::new();
        assert_eq!(leds.drain_dirty_midi(&mut packets), 3);
        assert_eq!(packets[0], [0x90, 36, 3]);
        assert_eq!(packets[1], [0x99, 99, 21]);
        assert_eq!(packets[2], [0xB0, 85, 127]);

        // Re-setting the exact same values produces 0 packets
        leds.set_pad(p0, LedColor::RED);
        leds.set_button(Push3Button::Play, LedColor::WHITE);
        packets.clear();
        assert_eq!(leds.drain_dirty_midi(&mut packets), 0);

        // Changing 1 pad produces exactly 1 packet
        leds.set_pad(p0, LedColor::BLUE);
        assert_eq!(leds.drain_dirty_midi(&mut packets), 1);
        assert_eq!(packets, vec![[0x90, 36, 45]]);
    }

    #[test]
    fn mark_all_dirty_resyncs_all_64_pads_and_71_buttons() {
        let mut leds = LedSurface::new();
        leds.mark_all_dirty();
        let mut packets = Vec::new();
        let count = leds.drain_dirty_midi(&mut packets);
        assert_eq!(count, 64 + 71);
    }

    #[test]
    fn palette_and_brightness_sysex_encode_properly() {
        let entry = set_palette_entry_sysex(5, Rgb8::new(255, 128, 0), 200);
        assert_eq!(
            entry,
            vec![
                0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x03, 5, 0x7F, 0x01, 0x00, 0x01, 0x00, 0x00,
                0x48, 0x01, 0xF7
            ]
        );
        assert_eq!(
            reapply_palette_sysex(),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x05, 0xF7]
        );
        assert_eq!(
            set_led_brightness_sysex(127),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x06, 0x7F, 0xF7]
        );
    }
}
