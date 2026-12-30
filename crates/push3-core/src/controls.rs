//! Strongly typed Ableton Push 3 hardware controls, pad coordinates, and MIDI event decoder (`REQ-LIB-020`).
//!
//! All CC numbers, note numbers, Jog Wheel controls, touchstrip messages, and MPE expression
//! messages in this module were empirically verified against physical Push 3 Controller hardware
//! (Firmware `v1.0 build 91`) in Milestone M0 (`tests/fixtures/m0-*.json*`).

use std::fmt;

use crate::constants::{PAD_NOTE_MAX, PAD_NOTE_MIN};
use crate::sysex::{Push3SysExMessage, parse_sysex};

/// Capacitive touch MIDI note for the Push 3 Touchstrip (`Note 12` / `0x0C`).
pub const TOUCHSTRIP_TOUCH_NOTE: u8 = 12;

/// Capacitive touch MIDI note for the Push 3 Jog Wheel (`Note 11` / `0x0B`).
pub const JOG_WHEEL_TOUCH_NOTE: u8 = 11;

/// Relative rotation CC for the Push 3 Jog Wheel (`CC 70` / `0x46`).
pub const JOG_WHEEL_ROTATE_CC: u8 = 70;

/// Tilt-left button CC for the Push 3 Jog Wheel (`CC 93` / `0x5D`).
pub const JOG_WHEEL_TILT_LEFT_CC: u8 = 93;

/// Press/click button CC for the Push 3 Jog Wheel (`CC 94` / `0x5E`).
pub const JOG_WHEEL_PRESS_CC: u8 = 94;

/// Tilt-right button CC for the Push 3 Jog Wheel (`CC 95` / `0x5F`).
pub const JOG_WHEEL_TILT_RIGHT_CC: u8 = 95;

/// MPE Y-axis (vertical pad slide) CC number sent on member channels `2..=16`.
pub const MPE_SLIDE_CC: u8 = 74;

/// Validated `(row, col)` coordinate on the Push 3 `8x8` pad grid.
///
/// - `row`: `0` (bottom row) .. `7` (top row)
/// - `col`: `0` (leftmost column) .. `7` (rightmost column)
///
/// # Example
/// ```
/// use push3_core::PadCoord;
///
/// let bottom_left = PadCoord::new(0, 0).unwrap();
/// assert_eq!(bottom_left.to_note(), 36);
/// assert_eq!(PadCoord::from_note(99), PadCoord::new(7, 7));
/// assert_eq!(PadCoord::new(8, 0), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PadCoord {
    row: u8,
    col: u8,
}

impl PadCoord {
    /// Creates a validated pad coordinate if `row < 8` and `col < 8`.
    pub const fn new(row: u8, col: u8) -> Option<Self> {
        if row < 8 && col < 8 {
            Some(Self { row, col })
        } else {
            None
        }
    }

    /// Converts a Push 3 pad MIDI note (`36..=99`) into a [`PadCoord`].
    pub const fn from_note(note: u8) -> Option<Self> {
        if note < PAD_NOTE_MIN || note > PAD_NOTE_MAX {
            return None;
        }
        let idx = note - PAD_NOTE_MIN;
        Some(Self {
            row: idx / 8,
            col: idx % 8,
        })
    }

    /// Returns the row index (`0` = bottom .. `7` = top).
    pub const fn row(self) -> u8 {
        self.row
    }

    /// Returns the column index (`0` = left .. `7` = right).
    pub const fn col(self) -> u8 {
        self.col
    }

    /// Returns the linear pad index (`0..=63`, bottom-left to top-right).
    pub const fn index(self) -> usize {
        (self.row as usize) * 8 + (self.col as usize)
    }

    /// Converts this pad coordinate to its Push 3 MIDI note (`36..=99`).
    pub const fn to_note(self) -> u8 {
        PAD_NOTE_MIN + self.row * 8 + self.col
    }
}

impl fmt::Display for PadCoord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.row, self.col)
    }
}

/// Decodes a 7-bit MIDI relative 2's-complement encoder value (`1..=63` CW, `65..=127` CCW) to signed delta.
pub const fn decode_relative_encoder(value: u8) -> i8 {
    if value < 64 {
        value.cast_signed()
    } else {
        (value as i16 - 128) as i8
    }
}

/// Physical touch-sensitive rotary encoders on Ableton Push 3 Controller (excluding Jog Wheel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Push3Encoder {
    /// Main 8 encoders above the LCD (`0` = leftmost .. `7` = rightmost).
    /// Rotate: `CC 71..=78`, Touch: `Note 0..=7`.
    Main(u8),
    /// Master Volume encoder (top right). Rotate: `CC 79`, Touch: `Note 8`.
    Master,
    /// Tempo encoder (top left). Rotate: `CC 14`, Touch: `Note 10`.
    Tempo,
}

impl Push3Encoder {
    /// Maps a Channel 1 relative encoder CC to its [`Push3Encoder`].
    pub const fn from_cc(cc: u8) -> Option<Self> {
        match cc {
            71..=78 => Some(Self::Main(cc - 71)),
            79 => Some(Self::Master),
            14 => Some(Self::Tempo),
            _ => None,
        }
    }

    /// Returns the Channel 1 relative rotation CC for this encoder.
    pub const fn to_cc(self) -> u8 {
        match self {
            Self::Main(idx) => 71 + idx,
            Self::Master => 79,
            Self::Tempo => 14,
        }
    }

    /// Maps a Channel 1 capacitive touch note to its [`Push3Encoder`].
    pub const fn from_touch_note(note: u8) -> Option<Self> {
        match note {
            0..=7 => Some(Self::Main(note)),
            8 => Some(Self::Master),
            10 => Some(Self::Tempo),
            _ => None,
        }
    }

    /// Returns the Channel 1 capacitive touch note for this encoder.
    pub const fn to_touch_note(self) -> u8 {
        match self {
            Self::Main(idx) => idx,
            Self::Master => 8,
            Self::Tempo => 10,
        }
    }
}

/// All 71 physical hardware buttons on Ableton Push 3 Controller (excluding the 3 Jog Wheel switches).
///
/// Every CC number was empirically verified against Push 3 Controller hardware in Milestone M0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Push3Button {
    /// `CC 3` — Tap Tempo
    TapTempo,
    /// `CC 9` — Metronome
    Metronome,
    /// `CC 20..=27` — 8 buttons directly below the LCD (`0` = leftmost .. `7` = rightmost)
    LowerDisplay(u8),
    /// `CC 28` — Master / Main Track
    MasterTrack,
    /// `CC 29` — Stop Clip
    StopClip,
    /// `CC 30` — Setup
    Setup,
    /// `CC 31` — Layout
    Layout,
    /// `CC 32` — Add (`+`)
    Add,
    /// `CC 33` — Swap (Hot-Swap)
    Swap,
    /// `CC 34` — Push 3 Session / Overview button (`CC 34`; distinct from `CC 51`)
    SessionOverview,
    /// `CC 35` — Convert
    Convert,
    /// `CC 36..=43` — 8 Scene Launch / Repeat Division buttons aligned with pad rows:
    /// `0` = bottom (`CC 36`), `7` = top (`CC 43`).
    SceneRow(u8),
    /// `CC 44` — Left arrow
    Left,
    /// `CC 45` — Right arrow
    Right,
    /// `CC 46` — Up arrow
    Up,
    /// `CC 47` — Down arrow
    Down,
    /// `CC 48` — Select
    Select,
    /// `CC 49` — Shift
    Shift,
    /// `CC 50` — Note
    Note,
    /// `CC 51` — Session
    Session,
    /// `CC 54` — Octave Down
    OctaveDown,
    /// `CC 55` — Octave Up
    OctaveUp,
    /// `CC 56` — Repeat
    Repeat,
    /// `CC 57` — Accent
    Accent,
    /// `CC 58` — Scale
    Scale,
    /// `CC 59` — User
    User,
    /// `CC 60` — Mute
    Mute,
    /// `CC 61` — Solo
    Solo,
    /// `CC 62` — Page Left
    PageLeft,
    /// `CC 63` — Page Right
    PageRight,
    /// `CC 65` — Capture MIDI
    Capture,
    /// `CC 80` — Sets (Files)
    Sets,
    /// `CC 81` — Learn (Help)
    Learn,
    /// `CC 82` — Save
    Save,
    /// `CC 83` — Lock
    Lock,
    /// `CC 85` — Play
    Play,
    /// `CC 86` — Record
    Record,
    /// `CC 88` — Duplicate
    Duplicate,
    /// `CC 89` — Automate
    Automate,
    /// `CC 90` — Fixed Length
    FixedLength,
    /// `CC 91` — Session D-Pad Center
    SessionDpadCenter,
    /// `CC 92` — New
    New,
    /// `CC 102..=109` — 8 buttons directly above the LCD (`0` = leftmost .. `7` = rightmost)
    UpperDisplay(u8),
    /// `CC 110` — Device
    Device,
    /// `CC 112` — Mix
    Mix,
    /// `CC 113` — Clip
    Clip,
    /// `CC 116` — Quantize
    Quantize,
    /// `CC 117` — Double Loop
    DoubleLoop,
    /// `CC 118` — Delete
    Delete,
    /// `CC 119` — Undo
    Undo,
}

impl Push3Button {
    /// Helper for the 8 buttons above the LCD (`0` = leftmost `CC 102` .. `7` = rightmost `CC 109`).
    pub const fn upper_display(index: u8) -> Option<Self> {
        if index < 8 {
            Some(Self::UpperDisplay(index))
        } else {
            None
        }
    }

    /// Helper for the 8 buttons below the LCD (`0` = leftmost `CC 20` .. `7` = rightmost `CC 27`).
    pub const fn lower_display(index: u8) -> Option<Self> {
        if index < 8 {
            Some(Self::LowerDisplay(index))
        } else {
            None
        }
    }

    /// Helper for the 8 Scene buttons indexed top-to-bottom (`0` = top `CC 43` .. `7` = bottom `CC 36`).
    pub const fn scene_top_down(index: u8) -> Option<Self> {
        if index < 8 {
            Some(Self::SceneRow(7 - index))
        } else {
            None
        }
    }

    /// Maps a Channel 1 MIDI CC number to its corresponding [`Push3Button`].
    pub const fn from_cc(cc: u8) -> Option<Self> {
        match cc {
            3 => Some(Self::TapTempo),
            9 => Some(Self::Metronome),
            20..=27 => Some(Self::LowerDisplay(cc - 20)),
            28 => Some(Self::MasterTrack),
            29 => Some(Self::StopClip),
            30 => Some(Self::Setup),
            31 => Some(Self::Layout),
            32 => Some(Self::Add),
            33 => Some(Self::Swap),
            34 => Some(Self::SessionOverview),
            35 => Some(Self::Convert),
            36..=43 => Some(Self::SceneRow(cc - 36)),
            44 => Some(Self::Left),
            45 => Some(Self::Right),
            46 => Some(Self::Up),
            47 => Some(Self::Down),
            48 => Some(Self::Select),
            49 => Some(Self::Shift),
            50 => Some(Self::Note),
            51 => Some(Self::Session),
            54 => Some(Self::OctaveDown),
            55 => Some(Self::OctaveUp),
            56 => Some(Self::Repeat),
            57 => Some(Self::Accent),
            58 => Some(Self::Scale),
            59 => Some(Self::User),
            60 => Some(Self::Mute),
            61 => Some(Self::Solo),
            62 => Some(Self::PageLeft),
            63 => Some(Self::PageRight),
            65 => Some(Self::Capture),
            80 => Some(Self::Sets),
            81 => Some(Self::Learn),
            82 => Some(Self::Save),
            83 => Some(Self::Lock),
            85 => Some(Self::Play),
            86 => Some(Self::Record),
            88 => Some(Self::Duplicate),
            89 => Some(Self::Automate),
            90 => Some(Self::FixedLength),
            91 => Some(Self::SessionDpadCenter),
            92 => Some(Self::New),
            102..=109 => Some(Self::UpperDisplay(cc - 102)),
            110 => Some(Self::Device),
            112 => Some(Self::Mix),
            113 => Some(Self::Clip),
            116 => Some(Self::Quantize),
            117 => Some(Self::DoubleLoop),
            118 => Some(Self::Delete),
            119 => Some(Self::Undo),
            _ => None,
        }
    }

    /// Returns the Channel 1 MIDI CC number used for both input events and LED output feedback.
    pub const fn to_cc(self) -> u8 {
        match self {
            Self::TapTempo => 3,
            Self::Metronome => 9,
            Self::LowerDisplay(i) => 20 + i,
            Self::MasterTrack => 28,
            Self::StopClip => 29,
            Self::Setup => 30,
            Self::Layout => 31,
            Self::Add => 32,
            Self::Swap => 33,
            Self::SessionOverview => 34,
            Self::Convert => 35,
            Self::SceneRow(r) => 36 + r,
            Self::Left => 44,
            Self::Right => 45,
            Self::Up => 46,
            Self::Down => 47,
            Self::Select => 48,
            Self::Shift => 49,
            Self::Note => 50,
            Self::Session => 51,
            Self::OctaveDown => 54,
            Self::OctaveUp => 55,
            Self::Repeat => 56,
            Self::Accent => 57,
            Self::Scale => 58,
            Self::User => 59,
            Self::Mute => 60,
            Self::Solo => 61,
            Self::PageLeft => 62,
            Self::PageRight => 63,
            Self::Capture => 65,
            Self::Sets => 80,
            Self::Learn => 81,
            Self::Save => 82,
            Self::Lock => 83,
            Self::Play => 85,
            Self::Record => 86,
            Self::Duplicate => 88,
            Self::Automate => 89,
            Self::FixedLength => 90,
            Self::SessionDpadCenter => 91,
            Self::New => 92,
            Self::UpperDisplay(i) => 102 + i,
            Self::Device => 110,
            Self::Mix => 112,
            Self::Clip => 113,
            Self::Quantize => 116,
            Self::DoubleLoop => 117,
            Self::Delete => 118,
            Self::Undo => 119,
        }
    }
}

/// Unified, strongly typed hardware input event decoded from raw Push 3 MIDI/`SysEx` (`REQ-LIB-020`).
#[derive(Debug, Clone, PartialEq)]
pub enum Push3Event {
    /// Pad pressed (`channel: 1..=16`, `velocity: 0.0..=1.0`).
    PadPress {
        /// Validated pad coordinate (`0..=7`, `0..=7`).
        pad: PadCoord,
        /// Normalized attack velocity (`0.0..=1.0`).
        velocity: f32,
        /// 1-based MIDI channel (`1` in classic mode, `2..=16` in MPE mode).
        channel: u8,
    },
    /// Pad released (`channel: 1..=16`, `release_velocity: 0.0..=1.0`).
    PadRelease {
        /// Validated pad coordinate (`0..=7`, `0..=7`).
        pad: PadCoord,
        /// Normalized release velocity (`0.0..=1.0`).
        release_velocity: f32,
        /// 1-based MIDI channel (`1` in classic mode, `2..=16` in MPE mode).
        channel: u8,
    },
    /// MPE per-voice horizontal pitch bend (`channel: 2..=16`, `normalized: -1.0..=+1.0`).
    MpePitchBend {
        /// 1-based MPE member channel (`2..=16`).
        channel: u8,
        /// Raw 14-bit MIDI pitch bend (`0..=16383`, center `8192`).
        raw_14bit: u16,
        /// Normalized bipolar bend (`-1.0..=+1.0`).
        normalized: f32,
    },
    /// MPE per-voice vertical slide (`CC 74` on `channel: 2..=16`, `normalized: 0.0..=1.0`).
    MpeSlide {
        /// 1-based MPE member channel (`2..=16`).
        channel: u8,
        /// Raw 7-bit CC 74 value (`0..=127`).
        raw_7bit: u8,
        /// Normalized vertical slide (`0.0..=1.0`).
        normalized: f32,
    },
    /// MPE per-voice pressure (Channel Pressure on `channel: 2..=16`, `normalized: 0.0..=1.0`).
    MpePressure {
        /// 1-based MPE member channel (`2..=16`).
        channel: u8,
        /// Raw 7-bit pressure value (`0..=127`).
        raw_7bit: u8,
        /// Normalized pressure (`0.0..=1.0`).
        normalized: f32,
    },
    /// Non-MPE Polyphonic Key Aftertouch (`0xA0`).
    PadPolyAftertouch {
        /// Validated pad coordinate.
        pad: PadCoord,
        /// Normalized polyphonic pressure (`0.0..=1.0`).
        pressure: f32,
    },
    /// Non-MPE Channel Aftertouch on Channel 1 (`0xD0`).
    ChannelAftertouch {
        /// Normalized global pressure (`0.0..=1.0`).
        pressure: f32,
    },
    /// Rotary encoder turned by signed relative detent delta.
    EncoderTurn {
        /// Which encoder turned.
        encoder: Push3Encoder,
        /// Signed relative delta (`> 0` clockwise, `< 0` counter-clockwise).
        delta: i8,
    },
    /// Rotary encoder capacitive touch state changed.
    EncoderTouch {
        /// Which encoder was touched or released.
        encoder: Push3Encoder,
        /// `true` when finger touches the cap, `false` on release.
        touched: bool,
    },
    /// Push 3 Jog Wheel rotated (`CC 70`).
    JogWheelRotate {
        /// Signed relative detent delta.
        delta: i8,
    },
    /// Push 3 Jog Wheel capacitive touch (`Note 11`).
    JogWheelTouch {
        /// `true` when touched, `false` on release.
        touched: bool,
    },
    /// Push 3 Jog Wheel pressed/clicked (`CC 94`).
    JogWheelPress {
        /// `true` on press, `false` on release.
        pressed: bool,
    },
    /// Push 3 Jog Wheel tilted left (`CC 93`).
    JogWheelTiltLeft {
        /// `true` on tilt press, `false` on release.
        pressed: bool,
    },
    /// Push 3 Jog Wheel tilted right (`CC 95`).
    JogWheelTiltRight {
        /// `true` on tilt press, `false` on release.
        pressed: bool,
    },
    /// Physical hardware button pressed or released.
    Button {
        /// Which of the 71 buttons changed state.
        button: Push3Button,
        /// `true` on press, `false` on release.
        pressed: bool,
    },
    /// Touchstrip capacitive touch (`Note 12`).
    TouchstripTouch {
        /// `true` on touch, `false` on release.
        touched: bool,
    },
    /// Touchstrip position (`Ch 1 PitchBend`, `normalized: -1.0..=+1.0`).
    TouchstripMove {
        /// Raw 14-bit pitch bend (`0..=16383`, center `8192`).
        raw_14bit: u16,
        /// Normalized bipolar position (`-1.0..=+1.0`).
        normalized: f32,
    },
    /// MIDI Active Sensing heartbeat (`0xFE`, emitted every ~270 ms by Push 3).
    ActiveSensing,
    /// Decoded `SysEx` reply/command.
    SysEx(Push3SysExMessage),
}

impl fmt::Display for Push3Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PadPress {
                pad,
                velocity,
                channel,
            } => write!(f, "PadPress    ch={channel:2} pad={pad} vel={velocity:.2}"),
            Self::PadRelease {
                pad,
                release_velocity,
                channel,
            } => write!(
                f,
                "PadRelease  ch={channel:2} pad={pad} rvel={release_velocity:.2}"
            ),
            Self::MpePitchBend {
                channel,
                raw_14bit,
                normalized,
            } => write!(
                f,
                "MpeBend     ch={channel:2} x={normalized:+.3} (raw={raw_14bit})"
            ),
            Self::MpeSlide {
                channel,
                raw_7bit,
                normalized,
            } => write!(
                f,
                "MpeSlide    ch={channel:2} y={normalized:.3} (raw={raw_7bit:3})"
            ),
            Self::MpePressure {
                channel,
                raw_7bit,
                normalized,
            } => write!(
                f,
                "MpePressure ch={channel:2} z={normalized:.3} (raw={raw_7bit:3})"
            ),
            Self::PadPolyAftertouch { pad, pressure } => {
                write!(f, "PolyAT      pad={pad} p={pressure:.3}")
            }
            Self::ChannelAftertouch { pressure } => write!(f, "ChannelAT   p={pressure:.3}"),
            Self::EncoderTurn { encoder, delta } => {
                write!(f, "EncoderTurn {encoder:?} delta={delta:+}")
            }
            Self::EncoderTouch { encoder, touched } => {
                write!(f, "EncoderTouch {encoder:?} touched={touched}")
            }
            Self::JogWheelRotate { delta } => write!(f, "JogRotate   delta={delta:+}"),
            Self::JogWheelTouch { touched } => write!(f, "JogTouch    touched={touched}"),
            Self::JogWheelPress { pressed } => write!(f, "JogPress    pressed={pressed}"),
            Self::JogWheelTiltLeft { pressed } => write!(f, "JogTiltL    pressed={pressed}"),
            Self::JogWheelTiltRight { pressed } => write!(f, "JogTiltR    pressed={pressed}"),
            Self::Button { button, pressed } => {
                write!(f, "Button      {button:?} pressed={pressed}")
            }
            Self::TouchstripTouch { touched } => write!(f, "StripTouch  touched={touched}"),
            Self::TouchstripMove {
                raw_14bit,
                normalized,
            } => write!(f, "StripMove   val={normalized:+.3} (raw={raw_14bit})"),
            Self::ActiveSensing => write!(f, "ActiveSensing (0xFE)"),
            Self::SysEx(msg) => write!(f, "SysEx       {msg:?}"),
        }
    }
}

#[inline]
fn normalize_u7(v: u8) -> f32 {
    f32::from(v & 0x7F) / 127.0
}

#[inline]
fn decode_pitch_bend_14bit(lo: u8, hi: u8) -> (u16, f32) {
    let raw = u16::from(lo & 0x7F) | (u16::from(hi & 0x7F) << 7);
    let centered = f32::from(raw) - 8192.0;
    let norm = if centered >= 0.0 {
        centered / 8191.0
    } else {
        centered / 8192.0
    };
    (raw, norm.clamp(-1.0, 1.0))
}

fn decode_note_on(channel: u8, note: u8, vel: u8) -> Option<Push3Event> {
    if let Some(pad) = PadCoord::from_note(note) {
        if vel == 0 {
            return Some(Push3Event::PadRelease {
                pad,
                release_velocity: 0.0,
                channel,
            });
        }
        return Some(Push3Event::PadPress {
            pad,
            velocity: normalize_u7(vel),
            channel,
        });
    }
    if channel == 1 {
        let touched = vel > 0;
        if note == JOG_WHEEL_TOUCH_NOTE {
            return Some(Push3Event::JogWheelTouch { touched });
        }
        if note == TOUCHSTRIP_TOUCH_NOTE {
            return Some(Push3Event::TouchstripTouch { touched });
        }
        if let Some(encoder) = Push3Encoder::from_touch_note(note) {
            return Some(Push3Event::EncoderTouch { encoder, touched });
        }
    }
    None
}

fn decode_cc(channel: u8, cc: u8, val: u8) -> Option<Push3Event> {
    if channel >= 2 {
        return (cc == MPE_SLIDE_CC).then(|| Push3Event::MpeSlide {
            channel,
            raw_7bit: val & 0x7F,
            normalized: normalize_u7(val),
        });
    }

    match cc {
        JOG_WHEEL_ROTATE_CC => Some(Push3Event::JogWheelRotate {
            delta: decode_relative_encoder(val),
        }),
        JOG_WHEEL_TILT_LEFT_CC => Some(Push3Event::JogWheelTiltLeft { pressed: val > 0 }),
        JOG_WHEEL_PRESS_CC => Some(Push3Event::JogWheelPress { pressed: val > 0 }),
        JOG_WHEEL_TILT_RIGHT_CC => Some(Push3Event::JogWheelTiltRight { pressed: val > 0 }),
        _ => {
            if let Some(encoder) = Push3Encoder::from_cc(cc) {
                return Some(Push3Event::EncoderTurn {
                    encoder,
                    delta: decode_relative_encoder(val),
                });
            }
            Push3Button::from_cc(cc).map(|button| Push3Event::Button {
                button,
                pressed: val > 0,
            })
        }
    }
}

/// Decodes a single raw Push 3 MIDI or `SysEx` packet into a strongly typed [`Push3Event`].
///
/// Returns `None` for unrecognized/ignored MIDI packets (e.g., `All Notes Off` `CC 123`) without panicking.
pub fn decode_midi_event(msg: &[u8]) -> Option<Push3Event> {
    let &status = msg.first()?;

    if status == 0xFE {
        return Some(Push3Event::ActiveSensing);
    }
    if status == 0xF0 {
        return parse_sysex(msg).ok().map(Push3Event::SysEx);
    }

    let msg_type = status & 0xF0;
    let channel = (status & 0x0F) + 1;

    match (msg_type, msg.len()) {
        (0x90, 3) => decode_note_on(channel, msg[1], msg[2]),
        (0x80, 3) => {
            let pad = PadCoord::from_note(msg[1])?;
            Some(Push3Event::PadRelease {
                pad,
                release_velocity: normalize_u7(msg[2]),
                channel,
            })
        }
        (0xA0, 3) => {
            let pad = PadCoord::from_note(msg[1])?;
            Some(Push3Event::PadPolyAftertouch {
                pad,
                pressure: normalize_u7(msg[2]),
            })
        }
        (0xB0, 3) => decode_cc(channel, msg[1], msg[2]),
        (0xD0, 2) => {
            let raw = msg[1] & 0x7F;
            if channel >= 2 {
                Some(Push3Event::MpePressure {
                    channel,
                    raw_7bit: raw,
                    normalized: normalize_u7(raw),
                })
            } else {
                Some(Push3Event::ChannelAftertouch {
                    pressure: normalize_u7(raw),
                })
            }
        }
        (0xE0, 3) => {
            let (raw_14bit, normalized) = decode_pitch_bend_14bit(msg[1], msg[2]);
            if channel == 1 {
                Some(Push3Event::TouchstripMove {
                    raw_14bit,
                    normalized,
                })
            } else {
                Some(Push3Event::MpePitchBend {
                    channel,
                    raw_14bit,
                    normalized,
                })
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn pad_coord_roundtrips_all_64_pads_and_rejects_out_of_bounds() {
        for row in 0..8 {
            for col in 0..8 {
                let pad = PadCoord::new(row, col).unwrap();
                assert_eq!(pad.row(), row);
                assert_eq!(pad.col(), col);
                assert_eq!(pad.index(), (row as usize) * 8 + (col as usize));
                assert_eq!(PadCoord::from_note(pad.to_note()), Some(pad));
                assert_eq!(format!("{pad}"), format!("({row}, {col})"));
            }
        }
        assert_eq!(PadCoord::new(8, 0), None);
        assert_eq!(PadCoord::new(0, 8), None);
        assert_eq!(PadCoord::from_note(35), None);
        assert_eq!(PadCoord::from_note(100), None);
    }

    #[test]
    fn relative_encoder_twos_complement_decoding() {
        assert_eq!(decode_relative_encoder(0), 0);
        assert_eq!(decode_relative_encoder(1), 1);
        assert_eq!(decode_relative_encoder(63), 63);
        assert_eq!(decode_relative_encoder(64), -64);
        assert_eq!(decode_relative_encoder(125), -3);
        assert_eq!(decode_relative_encoder(127), -1);
    }

    /// Verifies all 71 physical Push 3 buttons round-trip bijectively (`CC -> Push3Button -> CC`)
    /// and never collide with encoder or Jog Wheel CCs.
    #[test]
    fn all_71_buttons_roundtrip_and_do_not_collide() {
        let mut count = 0usize;
        for cc in 0..=127u8 {
            if let Some(btn) = Push3Button::from_cc(cc) {
                assert_eq!(btn.to_cc(), cc, "CC {cc} failed round-trip");
                assert_eq!(
                    Push3Encoder::from_cc(cc),
                    None,
                    "CC {cc} collides with encoder"
                );
                assert_ne!(cc, JOG_WHEEL_ROTATE_CC);
                assert_ne!(cc, JOG_WHEEL_TILT_LEFT_CC);
                assert_ne!(cc, JOG_WHEEL_PRESS_CC);
                assert_ne!(cc, JOG_WHEEL_TILT_RIGHT_CC);
                count += 1;
            }
        }
        assert_eq!(count, 71, "Push 3 has exactly 71 non-jog button CCs");
    }

    #[test]
    fn button_and_encoder_helpers_validate_bounds() {
        assert_eq!(Push3Button::scene_top_down(0).unwrap().to_cc(), 43);
        assert_eq!(Push3Button::scene_top_down(7).unwrap().to_cc(), 36);
        assert_eq!(Push3Button::scene_top_down(8), None);
        assert_eq!(Push3Button::upper_display(0).unwrap().to_cc(), 102);
        assert_eq!(Push3Button::upper_display(7).unwrap().to_cc(), 109);
        assert_eq!(Push3Button::upper_display(8), None);
        assert_eq!(Push3Button::lower_display(0).unwrap().to_cc(), 20);
        assert_eq!(Push3Button::lower_display(7).unwrap().to_cc(), 27);
        assert_eq!(Push3Button::lower_display(8), None);

        assert_eq!(Push3Encoder::from_cc(0), None);
        assert_eq!(Push3Encoder::from_touch_note(9), None);
        assert_eq!(Push3Encoder::from_touch_note(11), None);
    }

    #[test]
    fn decodes_all_event_variants_and_boundaries() {
        let p0 = PadCoord::new(0, 0).unwrap();

        // Pad NoteOn with velocity 0 -> PadRelease
        assert_eq!(
            decode_midi_event(&[0x90, 36, 0]),
            Some(Push3Event::PadRelease {
                pad: p0,
                release_velocity: 0.0,
                channel: 1,
            })
        );
        // NoteOff with release velocity
        assert_eq!(
            decode_midi_event(&[0x82, 36, 127]),
            Some(Push3Event::PadRelease {
                pad: p0,
                release_velocity: 1.0,
                channel: 3,
            })
        );
        // Poly AT & Channel AT
        assert_eq!(
            decode_midi_event(&[0xA0, 36, 127]),
            Some(Push3Event::PadPolyAftertouch {
                pad: p0,
                pressure: 1.0,
            })
        );
        assert_eq!(
            decode_midi_event(&[0xD0, 127]),
            Some(Push3Event::ChannelAftertouch { pressure: 1.0 })
        );
        // Pitch bend extremes on Touchstrip (Ch 1) and MPE (Ch 2)
        assert_eq!(
            decode_midi_event(&[0xE0, 0x00, 0x00]),
            Some(Push3Event::TouchstripMove {
                raw_14bit: 0,
                normalized: -1.0,
            })
        );
        assert_eq!(
            decode_midi_event(&[0xE0, 0x7F, 0x7F]),
            Some(Push3Event::TouchstripMove {
                raw_14bit: 16383,
                normalized: 1.0,
            })
        );
        assert_eq!(
            decode_midi_event(&[0xE1, 0x00, 0x40]),
            Some(Push3Event::MpePitchBend {
                channel: 2,
                raw_14bit: 8192,
                normalized: 0.0,
            })
        );
        // Active Sensing & SysEx
        assert_eq!(decode_midi_event(&[0xFE]), Some(Push3Event::ActiveSensing));
        assert!(matches!(
            decode_midi_event(&[0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01, 0x0A, 0x00, 0xF7]),
            Some(Push3Event::SysEx(_))
        ));
        // Unrecognized / ignored packets return None cleanly
        assert_eq!(decode_midi_event(&[]), None);
        assert_eq!(decode_midi_event(&[0xB1, 10, 64]), None); // non-CC74 on MPE ch 2
        assert_eq!(decode_midi_event(&[0x91, 0, 127]), None); // non-pad note on ch 2
        assert_eq!(decode_midi_event(&[0xB0, 123, 0]), None); // All Notes Off
        assert_eq!(decode_midi_event(&[0xC0, 5]), None); // Program Change
    }

    #[test]
    fn display_formatting_covers_all_event_variants() {
        let p0 = PadCoord::new(0, 0).unwrap();
        let samples = [
            Push3Event::PadPress {
                pad: p0,
                velocity: 0.5,
                channel: 2,
            },
            Push3Event::PadRelease {
                pad: p0,
                release_velocity: 0.5,
                channel: 2,
            },
            Push3Event::MpePitchBend {
                channel: 2,
                raw_14bit: 8192,
                normalized: 0.0,
            },
            Push3Event::MpeSlide {
                channel: 2,
                raw_7bit: 64,
                normalized: 0.5,
            },
            Push3Event::MpePressure {
                channel: 2,
                raw_7bit: 100,
                normalized: 0.78,
            },
            Push3Event::PadPolyAftertouch {
                pad: p0,
                pressure: 0.4,
            },
            Push3Event::ChannelAftertouch { pressure: 0.3 },
            Push3Event::EncoderTurn {
                encoder: Push3Encoder::Main(0),
                delta: 1,
            },
            Push3Event::EncoderTouch {
                encoder: Push3Encoder::Master,
                touched: true,
            },
            Push3Event::JogWheelRotate { delta: -1 },
            Push3Event::JogWheelTouch { touched: true },
            Push3Event::JogWheelPress { pressed: true },
            Push3Event::JogWheelTiltLeft { pressed: true },
            Push3Event::JogWheelTiltRight { pressed: false },
            Push3Event::Button {
                button: Push3Button::Play,
                pressed: true,
            },
            Push3Event::TouchstripTouch { touched: true },
            Push3Event::TouchstripMove {
                raw_14bit: 8192,
                normalized: 0.0,
            },
            Push3Event::ActiveSensing,
            Push3Event::SysEx(Push3SysExMessage::AbletonCommand {
                command: 0x0A,
                payload: vec![0x00],
            }),
        ];
        for ev in samples {
            assert_ne!(format!("{ev}"), "");
        }
    }

    proptest! {
        /// Fuzz test (`REQ-LIB-020`): Arbitrary byte streams must never panic `decode_midi_event`.
        #[test]
        fn prop_decode_midi_event_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            let _ = decode_midi_event(&bytes);
        }
    }
}
