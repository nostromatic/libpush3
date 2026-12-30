//! Core Ableton Push 3 Controller protocol, display wire encoding, and MIDI/`SysEx`/MPE codecs.
//!
//! `push3-core` is **100% safe Rust (`#![forbid(unsafe_code)]`)** with zero OS driver dependencies,
//! making all display encoding, `SysEx` framing, and hardware event decoding deterministic and
//! testable without physical hardware.
//!
//! # Quick Example
//!
//! ```
//! use push3_core::{
//!     DisplayWireFrame, PadCoord, Push3Button, Push3Event,
//!     constants::RGBA_FRAME_BYTES,
//!     decode_midi_event,
//! };
//!
//! // 1. Encode a 960x160 RGBA8888 framebuffer into Push 3 USB wire format (BGR565 + XOR)
//! let rgba = vec![0u8; RGBA_FRAME_BYTES];
//! let mut wire = DisplayWireFrame::new();
//! wire.encode_rgba(&rgba).unwrap();
//! assert_eq!(wire.header().len(), 16);
//! assert_eq!(wire.payload().len(), 327_680);
//!
//! // 2. Decode raw Push 3 MIDI into strongly typed events
//! let play_press = decode_midi_event(&[0xB0, 85, 127]);
//! assert_eq!(
//!     play_press,
//!     Some(Push3Event::Button {
//!         button: Push3Button::Play,
//!         pressed: true,
//!     })
//! );
//!
//! // 3. Convert between pad grid coordinates and MIDI notes
//! let pad = PadCoord::new(0, 0).unwrap();
//! assert_eq!(pad.to_note(), 36);
//! ```

pub mod constants;
pub mod controls;
pub mod display;
pub mod error;
pub mod sysex;

pub use controls::{PadCoord, Push3Button, Push3Encoder, Push3Event, decode_midi_event};
pub use display::{DisplayWireFrame, encode_rgba_frame_into, pack_bgr565};
pub use error::Push3Error;
pub use sysex::{AftertouchMode, MidiMode, Push3SysExMessage, parse_sysex};
