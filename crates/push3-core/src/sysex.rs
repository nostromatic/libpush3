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
    /// Polyphonic Key Pressure (Push 2 compatible).
    Poly = 0x01,
    /// Native Push 3 MIDI Polyphonic Expression (MPE).
    Mpe = 0x02,
}

/// Decoded Push 3 or Universal MIDI `SysEx` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Push3SysExMessage {
    /// Standard Universal Non-Realtime MIDI Device Identity Reply (`F0 7E ... F7`).
    DeviceIdentityReply {
        manufacturer_id: Vec<u8>,
        family: u16,
        model: u16,
        firmware_major: u8,
        firmware_minor: u8,
        build: u16,
    },
    /// Ableton Push 3 `SysEx` command (`F0 00 21 1D 01 01 <cmd> <payload...> F7`).
    AbletonCommand { command: u8, payload: Vec<u8> },
}

/// Builds a standard Universal MIDI Device Identity Request (`F0 7E 7F 06 01 F7`).
pub fn device_identity_request() -> [u8; 6] {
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
pub fn set_midi_mode(mode: MidiMode) -> Vec<u8> {
    build_ableton_sysex(0x0A, &[mode as u8])
}

/// Builds `Set Aftertouch / Expression Mode` (`0x1E`), including native Push 3 MPE (`0x02`).
pub fn set_aftertouch_mode(mode: AftertouchMode) -> Vec<u8> {
    build_ableton_sysex(0x1E, &[mode as u8])
}

/// Builds Push 3 `Set Per-Pad Pitch Bend (MPE X-Axis)` (`0x26 07 08 <02|00> 00`).
pub fn set_per_pad_pitch_bend(enabled: bool) -> Vec<u8> {
    let flag = if enabled { 0x02 } else { 0x00 };
    build_ableton_sysex(0x26, &[0x07, 0x08, flag, 0x00])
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

    // Universal Non-Realtime Identity Reply: F0 7E <chan> 06 02 <mfr...> <fam lo hi> <mod lo hi> <ver 4 bytes> ... F7
    if bytes.len() >= 17 && bytes[1] == 0x7E && bytes[3] == 0x06 && bytes[4] == 0x02 {
        // Extended 3-byte manufacturer ID starts with 0x00 (Ableton = 00 21 1D)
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

    /// Verifies `REQ-LIB-021`: MPE & per-pad pitch bend `SysEx` frames match documented Push 3 wire bytes.
    #[test]
    fn mpe_and_mode_sysex_builders_match_spec() {
        assert_eq!(
            set_midi_mode(MidiMode::Live),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x00, 0xF7]
        );
        assert_eq!(
            set_midi_mode(MidiMode::User),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x01, 0xF7]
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
            set_display_brightness(255),
            vec![0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x08, 0x7F, 0x01, 0xF7]
        );
    }

    #[test]
    fn parse_sysex_roundtrips_ableton_command_and_identity_reply() {
        let mpe_cmd = set_aftertouch_mode(AftertouchMode::Mpe);
        assert_eq!(
            parse_sysex(&mpe_cmd),
            Ok(Push3SysExMessage::AbletonCommand {
                command: 0x1E,
                payload: vec![0x02],
            })
        );

        // Simulated Ableton Push 3 identity reply
        let id_reply = [
            0xF0, 0x7E, 0x01, 0x06, 0x02, 0x00, 0x21, 0x1D, 0x69, 0x19, 0x00, 0x00, 0x01, 0x04,
            0x10, 0x00, 0xF7,
        ];
        assert_eq!(
            parse_sysex(&id_reply),
            Ok(Push3SysExMessage::DeviceIdentityReply {
                manufacturer_id: vec![0x00, 0x21, 0x1D],
                family: 0x69 | (0x19 << 7),
                model: 0,
                firmware_major: 1,
                firmware_minor: 4,
                build: 16,
            })
        );
    }

    proptest! {
        /// Fuzz test (`REQ-LIB-020`): Arbitrary byte streams must never panic `parse_sysex`.
        #[test]
        fn prop_parse_sysex_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..256)) {
            let _ = parse_sysex(&bytes);
        }
    }
}
