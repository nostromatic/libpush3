//! Core Ableton Push 3 Controller protocol, display wire encoding, and MIDI/SysEx/MPE codecs.
//!
//! This crate contains zero unsafe code and zero OS-specific driver calls so all protocol logic
//! can be unit-tested and property-fuzzed deterministically without physical hardware.

pub mod constants;
pub mod controls;
pub mod display;
pub mod error;
pub mod midi;
pub mod sysex;

pub use controls::{Push3Button, Push3Encoder, Push3Event};
pub use error::Push3Error;
