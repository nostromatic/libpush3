//! Ableton Push 3 `SysEx` message builders and zero-panic parser (`REQ-LIB-014`, `REQ-LIB-021`).

use crate::constants::{ABLETON_SYSEX_PREFIX, SYSEX_END};
use crate::error::Push3Error;

/// Push 3 MIDI routing mode (`Command 0x0A`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MidiMode {
    /// Live Port (Port 1) active; full controller access.
    Live = 0x00,
    /// User Port (Port 2) active; generic MIDI mode.
    User = 0x01,
    /// Both Live and User ports active simultaneously.
    Dual = 0x02,
}

/// Push 3 pad pressure / expression mode (`Command 0x1E`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AftertouchMode {
    /// Monophonic Channel Aftertouch.
    Channel = 0x00,
    /// Polyphonic Key Pressure (classic per-pad pressure without MPE channels).
    Poly = 0x01,
    /// Native Push 3 MIDI Polyphonic Expression (MPE on channels `2..=16`).
    Mpe = 0x02,
}

/// Decoded Push 3 or Universal MIDI `SysEx` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Push3SysExMessage {
    /// Standard Universal Non-Realtime MIDI Device Identity Reply (`F0 7E ... F7`).
    DeviceIdentityReply {
        /// 1-byte or 3-byte extended MIDI manufacturer ID (`[0x00, 0x21, 0x1D]` for Ableton).
        manufacturer_id: Vec<u8>,
        /// Device family identifier (14-bit little-endian).
        family: u16,
        /// Hardware model identifier (`3` for Ableton Push 3).
        model: u16,
        /// Firmware major version byte.
        firmware_major: u8,
        /// Firmware minor version byte.
        firmware_minor: u8,
        /// Firmware build number (14-bit little-endian).
        build: u16,
    },
    /// Ableton Push 3 `SysEx` command (`F0 00 21 1D 01 01 <cmd> <payload...> F7`).
    AbletonCommand {
        /// Ableton command byte (e.g., `0x0A` MIDI mode, `0x1E` aftertouch mode).
        command: u8,
        /// Command payload bytes (excluding `F7`).
        payload: Vec<u8>,
    },
}

/// Builds a standard Universal MIDI Device Identity Request (`F0 7E 7F 06 01 F7`).
pub const fn device_identity_request() -> [u8; 6] {
    [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7]
}

/// Builds an Ableton Push 3 `SysEx` frame: `F0 00 21 1D 01 01 <cmd> <payload...> F7`.
pub fn build_ableton_sysex(command: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ABLETON_SYSEX_PREFIX.len() + 2 + payload.len());
    out.extend_from_slice(&ABLETON_SYSEX_PREFIX);
    out.push(command);
    out.extend_from_slice(payload);
    out.push(SYSEX_END);
    out
}

/// Builds `Set MIDI Mode` (`0x0A`).
///
/// # Example
/// ```
/// use push3_core::sysex::{MidiMode, set_midi_mode};
///
/// assert_eq!(
///     set_midi_mode(MidiMode::Live),
///     vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x00, 0xF7]
/// );
/// ```
pub fn set_midi_mode(mode: MidiMode) -> Vec<u8> {
    build_ableton_sysex(0x0A, &[mode as u8])
}

/// Builds `Set Aftertouch / Expression Mode` (`0x1E`), including native Push 3 MPE (`0x02`).
pub fn set_aftertouch_mode(mode: AftertouchMode) -> Vec<u8> {
    build_ableton_sysex(0x1E, &[mode as u8])
}

/// Push 3 per-pad MPE pitch bend axis (`Command 0x26 07 08 <mode> 00`), empirically verified in M1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MpeBendMode {
    /// Per-pad pitch bend disabled (`0x00`).
    Off = 0x00,
    /// Vertical / Y-axis pitch bend (`0x01`).
    Vertical = 0x01,
    /// Horizontal / X-axis cross-pad pitch bend (`0x02`, ±48 semitones = `170.67` raw steps/pad).
    Horizontal = 0x02,
}

/// Builds Push 3 `Set Per-Pad MPE Pitch Bend Mode` (`0x26 07 08 <mode> 00`).
pub fn set_mpe_bend_mode(mode: MpeBendMode) -> Vec<u8> {
    build_ableton_sysex(0x26, &[0x07, 0x08, mode as u8, 0x00])
}

/// Builds Push 3 `Set Per-Pad Pitch Bend (MPE X-Axis)` (`0x26 07 08 <02|00> 00`).
pub fn set_per_pad_pitch_bend(enabled: bool) -> Vec<u8> {
    set_mpe_bend_mode(if enabled {
        MpeBendMode::Horizontal
    } else {
        MpeBendMode::Off
    })
}

/// Builds `Set Display Brightness` (`0x08 <lsb 7-bit> <msb 7-bit>`, range `0..=255`).
pub fn set_display_brightness(brightness: u8) -> Vec<u8> {
    let lsb = brightness & 0x7F;
    let msb = (brightness >> 7) & 0x01;
    build_ableton_sysex(0x08, &[lsb, msb])
}

/// Parses an incoming `SysEx` byte slice without panicking on malformed or truncated frames.
///
/// # Errors
/// Returns [`Push3Error::InvalidSysEx`] if framing (`F0`..`F7`), length, or header is invalid.
pub fn parse_sysex(bytes: &[u8]) -> Result<Push3SysExMessage, Push3Error> {
    if bytes.len() < 4 || bytes.first() != Some(&0xF0) || bytes.last() != Some(&SYSEX_END) {
        return Err(Push3Error::InvalidSysEx(
            "missing F0/F7 framing or too short",
        ));
    }

    // Ableton Push 3 command envelope: F0 00 21 1D 01 01 <cmd> <payload...> F7
    if bytes.starts_with(&ABLETON_SYSEX_PREFIX) {
        if bytes.len() < ABLETON_SYSEX_PREFIX.len() + 2 {
            return Err(Push3Error::InvalidSysEx("truncated Ableton SysEx command"));
        }
        let command = bytes[ABLETON_SYSEX_PREFIX.len()];
        let payload = bytes[ABLETON_SYSEX_PREFIX.len() + 1..bytes.len() - 1].to_vec();
        return Ok(Push3SysExMessage::AbletonCommand { command, payload });
    }

    // Universal Non-Realtime Identity Reply: F0 7E <chan> 06 02 <mfr...> <fam 2> <mod 2> <ver 4> ... F7
    if bytes.len() >= 15 && bytes[1] == 0x7E && bytes[3] == 0x06 && bytes[4] == 0x02 {
        let (mfr_end, mfr_id) = if bytes[5] == 0x00 {
            if bytes.len() < 17 {
                return Err(Push3Error::InvalidSysEx(
                    "truncated extended identity reply",
                ));
            }
            (8usize, bytes[5..8].to_vec())
        } else {
            (6usize, bytes[5..6].to_vec())
        };

        if bytes.len() < mfr_end + 9 {
            return Err(Push3Error::InvalidSysEx("truncated identity reply fields"));
        }

        let family = u16::from(bytes[mfr_end]) | (u16::from(bytes[mfr_end + 1]) << 7);
        let model = u16::from(bytes[mfr_end + 2]) | (u16::from(bytes[mfr_end + 3]) << 7);
        let firmware_major = bytes[mfr_end + 4];
        let firmware_minor = bytes[mfr_end + 5];
        let build = u16::from(bytes[mfr_end + 6]) | (u16::from(bytes[mfr_end + 7]) << 7);

        return Ok(Push3SysExMessage::DeviceIdentityReply {
            manufacturer_id: mfr_id,
            family,
            model,
            firmware_major,
            firmware_minor,
            build,
        });
    }

    Err(Push3Error::InvalidSysEx("unrecognized SysEx header"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Verifies `REQ-LIB-021`: All MIDI mode, aftertouch, and per-pad pitch bend `SysEx` frames.
    #[test]
    fn mpe_and_mode_sysex_builders_match_spec() {
        assert_eq!(
            device_identity_request(),
            [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7]
        );
        assert_eq!(
            set_midi_mode(MidiMode::Live),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x00, 0xF7]
        );
        assert_eq!(
            set_midi_mode(MidiMode::User),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x01, 0xF7]
        );
        assert_eq!(
            set_midi_mode(MidiMode::Dual),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x02, 0xF7]
        );
        assert_eq!(
            set_aftertouch_mode(AftertouchMode::Channel),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x1E, 0x00, 0xF7]
        );
        assert_eq!(
            set_aftertouch_mode(AftertouchMode::Poly),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x1E, 0x01, 0xF7]
        );
        assert_eq!(
            set_aftertouch_mode(AftertouchMode::Mpe),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x1E, 0x02, 0xF7]
        );
        assert_eq!(
            set_per_pad_pitch_bend(true),
            vec![
                0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x26, 0x07, 0x08, 0x02, 0x00, 0xF7
            ]
        );
        assert_eq!(
            set_mpe_bend_mode(MpeBendMode::Vertical),
            vec![
                0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x26, 0x07, 0x08, 0x01, 0x00, 0xF7
            ]
        );
        assert_eq!(
            set_per_pad_pitch_bend(false),
            vec![
                0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x26, 0x07, 0x08, 0x00, 0x00, 0xF7
            ]
        );
    }

    /// Verifies `REQ-LIB-014`: Display brightness encodes 7-bit LSB + MSB cleanly.
    #[test]
    fn display_brightness_sysex_encoding() {
        assert_eq!(
            set_display_brightness(0),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x08, 0x00, 0x00, 0xF7]
        );
        assert_eq!(
            set_display_brightness(127),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x08, 0x7F, 0x00, 0xF7]
        );
        assert_eq!(
            set_display_brightness(128),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x08, 0x00, 0x01, 0xF7]
        );
        assert_eq!(
            set_display_brightness(255),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x08, 0x7F, 0x01, 0xF7]
        );
    }

    #[test]
    fn parse_sysex_handles_valid_and_malformed_frames() {
        let mpe_cmd = set_aftertouch_mode(AftertouchMode::Mpe);
        assert_eq!(
            parse_sysex(&mpe_cmd),
            Ok(Push3SysExMessage::AbletonCommand {
                command: 0x1E,
                payload: vec![0x02],
            })
        );

        // 1-byte manufacturer ID identity reply
        let short_mfr = [
            0xF0, 0x7E, 0x00, 0x06, 0x02, 0x41, 0x01, 0x00, 0x02, 0x00, 0x03, 0x04, 0x05, 0x00,
            0xF7,
        ];
        assert_eq!(
            parse_sysex(&short_mfr),
            Ok(Push3SysExMessage::DeviceIdentityReply {
                manufacturer_id: vec![0x41],
                family: 1,
                model: 2,
                firmware_major: 3,
                firmware_minor: 4,
                build: 5,
            })
        );

        // Error branches
        assert!(parse_sysex(&[]).is_err());
        assert!(parse_sysex(&[0xF0, 0x01, 0xF7]).is_err());
        assert!(parse_sysex(&[0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0xF7]).is_err());
        assert!(parse_sysex(&[0xF0, 0x7E, 0x01, 0x06, 0x02, 0x00, 0x21, 0x1D, 0xF7]).is_err());
        assert!(
            parse_sysex(&[
                0xF0, 0x7E, 0x01, 0x06, 0x02, 0x00, 0x21, 0x1D, 0x69, 0x32, 0x03, 0x00, 0x01, 0x00,
                0x5B, 0xF7
            ])
            .is_err()
        );
        assert!(parse_sysex(&[0xF0, 0x01, 0x02, 0x03, 0xF7]).is_err());
    }

    proptest! {
        /// Fuzz test (`REQ-LIB-020`): Arbitrary byte streams must never panic `parse_sysex`.
        #[test]
        fn prop_parse_sysex_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
            let _ = parse_sysex(&bytes);
        }
    }
}
