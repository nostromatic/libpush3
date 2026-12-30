//! Headless CPU 2D vector renderer and 8-column widget toolkit for Ableton Push 3's `960x160` LCD
//! (`REQ-LIB-050`, `REQ-LIB-051`, `REQ-LIB-052`).
//!
//! Renders purely on the CPU into a `960x160` `RGBA8888` [`tiny_skia::Pixmap`] using `tiny-skia`
//! and `fontdue` with zero GPU/OpenGL or runtime-JIT dependencies — safe inside closed VST plugin
//! windows, macOS Hardened Runtime DAWs, and deterministic golden-image tests.

pub mod canvas;
pub mod demo;
pub mod pixel_font;
pub mod theme;
pub mod widgets;

pub use canvas::{FontFace, Push3Canvas, TextAlign};
pub use theme::{Color, Theme};
pub use widgets::{
    FooterSlot, HeaderSlot, ListItem, RotaryDialSpec, StepCell, draw_footer_bar, draw_header_bar,
    draw_rotary_dial, draw_scrollable_list, draw_step_sequencer, draw_toast, draw_waveform_scope,
};
