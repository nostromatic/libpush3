//! Basic Push 3 MIDI message classification and formatting helpers for M0 protocol probing.

use crate::constants::{PAD_NOTE_MAX, PAD_NOTE_MIN};
use crate::sysex::parse_sysex;

/// Converts a Push 3 pad MIDI note (`36..=99`) into `(row, col)` where `(0, 0)` is bottom-left.
pub const fn pad_note_to_coords(note: u8) -> Option<(u8, u8)> {
    if note < PAD_NOTE_MIN || note > PAD_NOTE_MAX {
        return None;
    }
    let idx = note - PAD_NOTE_MIN;
    Some((idx / 8, idx % 8))
}

/// Converts `(row, col)` (`0..=7`, `0..=7`) into a Push 3 pad MIDI note (`36..=99`).
pub const fn coords_to_pad_note(row: u8, col: u8) -> Option<u8> {
    if row > 7 || col > 7 {
        return None;
    }
    Some(PAD_NOTE_MIN + row * 8 + col)
}

/// Decodes a 7-bit MIDI relative 2's-complement encoder value (`1..=63` CW, `65..=127` CCW) to signed delta.
pub const fn decode_relative_encoder(value: u8) -> i8 {
    if value < 64 {
        value.cast_signed()
    } else {
        (value as i16 - 128) as i8
    }
}

/// Formats any raw MIDI/SysEx byte slice into a human-readable diagnostic summary for `push3-probe`.
pub fn format_midi_summary(msg: &[u8]) -> String {
    if msg.is_empty() {
        return "<empty>".to_string();
    }

    let status = msg[0];
    if status == 0xF0 {
        return match parse_sysex(msg) {
            Ok(parsed) => format!("SysEx: {parsed:?}"),
            Err(err) => format!("SysEx (unparsed: {err}) len={}", msg.len()),
        };
    }

    let msg_type = status & 0xF0;
    let ch = (status & 0x0F) + 1;

    match (msg_type, msg.len()) {
        (0x90, 3) => {
            let note = msg[1];
            let vel = msg[2];
            if let Some((row, col)) = pad_note_to_coords(note) {
                format!("PadNoteOn  ch={ch:2} note={note:3} pad=({row},{col}) vel={vel:3}")
            } else {
                format!("NoteOn     ch={ch:2} note={note:3} vel={vel:3} (touch/ctrl?)")
            }
        }
        (0x80, 3) => {
            let note = msg[1];
            let vel = msg[2];
            if let Some((row, col)) = pad_note_to_coords(note) {
                format!("PadNoteOff ch={ch:2} note={note:3} pad=({row},{col}) rvel={vel:3}")
            } else {
                format!("NoteOff    ch={ch:2} note={note:3} rvel={vel:3}")
            }
        }
        (0xB0, 3) => {
            let cc = msg[1];
            let val = msg[2];
            let rel = decode_relative_encoder(val);
            format!("CC         ch={ch:2} cc={cc:3} val={val:3} (rel={rel:+3})")
        }
        (0xA0, 3) => {
            let note = msg[1];
            let pressure = msg[2];
            if let Some((row, col)) = pad_note_to_coords(note) {
                format!("PolyAT     ch={ch:2} pad=({row},{col}) pressure={pressure:3}")
            } else {
                format!("PolyAT     ch={ch:2} note={note:3} pressure={pressure:3}")
            }
        }
        (0xD0, 2) => format!("ChanAT     ch={ch:2} pressure={:3}", msg[1]),
        (0xE0, 3) => {
            let raw14 = i16::from(msg[1]) | (i16::from(msg[2]) << 7);
            let centered = raw14 - 8192;
            format!("PitchBend  ch={ch:2} val={centered:+5} (raw={raw14})")
        }
        _ => format!("Other      status=0x{status:02X} len={}", msg.len()),
    }
}

/// Formats bytes as uppercase space-separated hex (e.g. `F0 00 21 1D`).
pub fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn pad_coords_roundtrip_all_64_pads() {
        for row in 0..8 {
            for col in 0..8 {
                let note = coords_to_pad_note(row, col).unwrap();
                assert_eq!(pad_note_to_coords(note), Some((row, col)));
            }
        }
        assert_eq!(pad_note_to_coords(35), None);
        assert_eq!(pad_note_to_coords(100), None);
        assert_eq!(coords_to_pad_note(8, 0), None);
    }

    #[test]
    fn relative_encoder_twos_complement_decoding() {
        assert_eq!(decode_relative_encoder(1), 1);
        assert_eq!(decode_relative_encoder(3), 3);
        assert_eq!(decode_relative_encoder(127), -1);
        assert_eq!(decode_relative_encoder(125), -3);
        assert_eq!(decode_relative_encoder(0), 0);
    }

    proptest! {
        #[test]
        fn prop_format_midi_summary_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            let _ = format_midi_summary(&bytes);
        }
    }
}
