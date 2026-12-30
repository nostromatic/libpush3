//! Milestone M0 Hardware Fixture Replay Tests (`REQ-LIB-020`, `REQ-LIB-021`).
//!
//! Replays real MIDI, `SysEx`, Jog Wheel, Encoder, Touchstrip, MPE, and Button captures recorded
//! from physical Ableton Push 3 Controller hardware (Firmware `v1.0 build 91`) to guarantee
//! `push3-core`'s decoders handle 100% of real-world hardware traffic accurately.

use std::collections::BTreeMap;
use std::path::PathBuf;

use push3_core::controls::{Push3Button, Push3Encoder, Push3Event, decode_midi_event};
use push3_core::mpe::MpeTracker;
use push3_core::sysex::Push3SysExMessage;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CapturedRecord {
    bytes: Vec<u8>,
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

#[test]
fn replay_m0_jog_encoders_touchstrip_capture() {
    let content = std::fs::read_to_string(fixture_path("m0-push3-capture.jsonl")).unwrap();
    let mut jog_rotates = 0usize;
    let mut jog_presses = 0usize;
    let mut jog_tilt_left = 0usize;
    let mut jog_tilt_right = 0usize;
    let mut jog_touches = 0usize;
    let mut encoder_turns = 0usize;
    let mut touchstrip_moves = 0usize;
    let mut identity_seen = false;
    let mut mpe_seen = false;

    for line in content.lines() {
        let rec: CapturedRecord = serde_json::from_str(line).unwrap();
        // Only CC 123 (All Notes Off sent on mode init) is expected to return None
        if rec.bytes == [0xB0, 0x7B, 0x00] {
            continue;
        }
        let ev = decode_midi_event(&rec.bytes)
            .unwrap_or_else(|| panic!("Unrecognized M0 hardware message: {:02X?}", rec.bytes));

        match ev {
            Push3Event::JogWheelRotate { .. } => jog_rotates += 1,
            Push3Event::JogWheelPress { pressed: true } => jog_presses += 1,
            Push3Event::JogWheelTiltLeft { pressed: true } => jog_tilt_left += 1,
            Push3Event::JogWheelTiltRight { pressed: true } => jog_tilt_right += 1,
            Push3Event::JogWheelTouch { .. } => jog_touches += 1,
            Push3Event::EncoderTurn { .. } => encoder_turns += 1,
            Push3Event::TouchstripMove { .. } => touchstrip_moves += 1,
            Push3Event::SysEx(Push3SysExMessage::DeviceIdentityReply {
                model: 3,
                firmware_major: 1,
                firmware_minor: 0,
                build: 91,
                ..
            }) => identity_seen = true,
            Push3Event::MpeSlide { .. } | Push3Event::MpePressure { .. } => mpe_seen = true,
            _ => {}
        }
    }

    assert!(
        identity_seen,
        "Push 3 Firmware v1.0 build 91 identity missing"
    );
    assert!(jog_rotates > 10, "expected Jog Wheel rotations");
    assert!(jog_presses >= 1, "expected Jog Wheel press");
    assert!(jog_tilt_left >= 1, "expected Jog Wheel tilt left");
    assert!(jog_tilt_right >= 1, "expected Jog Wheel tilt right");
    assert!(jog_touches >= 2, "expected Jog Wheel touch/release");
    assert!(encoder_turns > 100, "expected encoder turns");
    assert!(
        touchstrip_moves > 50,
        "expected touchstrip pitch bend moves"
    );
    assert!(mpe_seen, "expected MPE events");
}

#[test]
fn replay_m0_two_pad_mpe_capture() {
    let content = std::fs::read_to_string(fixture_path("m0-mpe-capture.jsonl")).unwrap();
    let mut pad_presses = 0usize;
    let mut pad_releases = 0usize;
    let mut mpe_x = 0usize;
    let mut mpe_y = 0usize;
    let mut mpe_z = 0usize;
    let mut channels = std::collections::BTreeSet::new();
    let mut tracker = MpeTracker::new();
    let mut max_polyphony = 0usize;

    for line in content.lines() {
        let rec: CapturedRecord = serde_json::from_str(line).unwrap();
        let ev = decode_midi_event(&rec.bytes)
            .unwrap_or_else(|| panic!("Unrecognized M0 MPE message: {:02X?}", rec.bytes));
        tracker.handle_event(&ev);
        max_polyphony = max_polyphony.max(tracker.active_voices().count());

        match ev {
            Push3Event::PadPress { channel, .. } => {
                pad_presses += 1;
                channels.insert(channel);
            }
            Push3Event::PadRelease { channel, .. } => {
                pad_releases += 1;
                channels.insert(channel);
            }
            Push3Event::MpePitchBend {
                channel,
                normalized,
                ..
            } => {
                assert!((-1.0..=1.0).contains(&normalized));
                mpe_x += 1;
                channels.insert(channel);
            }
            Push3Event::MpeSlide {
                channel,
                normalized,
                ..
            } => {
                assert!((0.0..=1.0).contains(&normalized));
                mpe_y += 1;
                channels.insert(channel);
            }
            Push3Event::MpePressure {
                channel,
                normalized,
                ..
            } => {
                assert!((0.0..=1.0).contains(&normalized));
                mpe_z += 1;
                channels.insert(channel);
            }
            Push3Event::SysEx(_) => {}
            other => panic!("Unexpected non-MPE event in MPE fixture: {other:?}"),
        }
    }

    assert!(pad_presses >= 5, "expected multiple MPE pad presses");
    assert_eq!(pad_presses, pad_releases, "all pressed pads released");
    assert!(channels.len() >= 4, "expected multi-channel MPE rotation");
    assert!(mpe_x > 50, "expected MPE X pitch bend updates");
    assert!(mpe_y > 500, "expected MPE Y CC74 updates");
    assert!(mpe_z > 150, "expected MPE Z pressure updates");
    assert!(
        max_polyphony >= 2,
        "expected simultaneous multi-pad polyphony in MpeTracker, got {max_polyphony}"
    );
    assert_eq!(
        tracker.active_voices().count(),
        0,
        "expected all MPE voices cleanly released at end of capture"
    );
}

#[test]
fn verified_71_button_fixture_matches_push3_button_enum_one_to_one() {
    let content = std::fs::read_to_string(fixture_path("m0-push3-buttons-verified.json")).unwrap();
    let map: BTreeMap<String, String> = serde_json::from_str(&content).unwrap();

    assert_eq!(map.len(), 71);
    for cc_str in map.keys() {
        let cc: u8 = cc_str.parse().unwrap();
        let btn = Push3Button::from_cc(cc)
            .unwrap_or_else(|| panic!("Verified Push 3 button CC {cc} missing from Push3Button"));
        assert_eq!(btn.to_cc(), cc);
        assert_eq!(
            decode_midi_event(&[0xB0, cc, 0x7F]),
            Some(Push3Event::Button {
                button: btn,
                pressed: true,
            })
        );
    }

    // Confirm all 10 encoders also round-trip cleanly
    let encoders = [
        Push3Encoder::Main(0),
        Push3Encoder::Main(1),
        Push3Encoder::Main(2),
        Push3Encoder::Main(3),
        Push3Encoder::Main(4),
        Push3Encoder::Main(5),
        Push3Encoder::Main(6),
        Push3Encoder::Main(7),
        Push3Encoder::Master,
        Push3Encoder::Tempo,
    ];
    for enc in encoders {
        assert_eq!(Push3Encoder::from_cc(enc.to_cc()), Some(enc));
        assert_eq!(
            Push3Encoder::from_touch_note(enc.to_touch_note()),
            Some(enc)
        );
    }
}

#[test]
fn replay_m1_mpe_cross_pad_glide_verifies_48_semitone_scaling() {
    let content = std::fs::read_to_string(fixture_path("m1-mpe-glide-capture.jsonl")).unwrap();
    let mut tracker = MpeTracker::new();
    let mut min_bend_semitones = 0.0f32;
    let mut max_polyphony = 0usize;

    for line in content.lines() {
        let rec: CapturedRecord = serde_json::from_str(line).unwrap();
        let ev = decode_midi_event(&rec.bytes)
            .unwrap_or_else(|| panic!("Unrecognized M1 glide message: {:02X?}", rec.bytes));
        tracker.handle_event(&ev);
        max_polyphony = max_polyphony.max(tracker.active_voices().count());
        if let Push3Event::MpePitchBend { normalized, .. } = ev {
            min_bend_semitones = min_bend_semitones.min(normalized * 48.0);
        }
    }

    // Verified on Push 3 hardware: gliding 2 pads left produces raw=7851 (-2.00 semitones at +/-48 st range)
    assert!(
        min_bend_semitones < -1.9 && min_bend_semitones > -2.1,
        "expected ~-2.0 semitone horizontal glide in M1 fixture, got {min_bend_semitones:.2}"
    );
    assert!(max_polyphony >= 1);
    assert_eq!(
        tracker.active_voices().count(),
        0,
        "expected all glide voices cleanly released at end of capture"
    );
}
