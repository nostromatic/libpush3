//! Panic-safe C11 ABI facade for `libpush3` (`REQ-LIB-040`, `REQ-LIB-041`).
//!
//! Every `extern "C"` entrypoint wraps its implementation in [`std::panic::catch_unwind`] so a
//! Rust panic can never unwind across the C/C++ boundary into a DAW or VCV Rack host process.
//! All memory ownership stays opaque inside [`Push3Handle`].

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use push3_core::constants::RGBA_FRAME_BYTES;
use push3_core::sysex::set_mpe_bend_mode;
use push3_core::{
    AftertouchMode, ConnectionState, LedAnimation, LedColor, MpeBendMode, PadCoord, Push3Button,
    Push3Encoder, Push3Error, Push3Event, Push3Session, Rgb8, SessionConfig, SimulatorHandle,
};

/// Status code returned by all fallible C ABI functions (`REQ-LIB-041`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push3Status {
    /// Operation succeeded.
    Ok = 0,
    /// Required pointer argument was `NULL`.
    NullPointer = 1,
    /// Input parameter was outside its valid range (e.g. pad row >= 8 or wrong RGBA length).
    InvalidArgument = 2,
    /// No Ableton Push 3 Controller was found on USB or MIDI.
    DeviceNotFound = 3,
    /// Push 3 is connected, but held exclusively by another host (e.g. Ableton Live).
    DeviceBusy = 4,
    /// Underlying USB or MIDI transport I/O error.
    IoError = 5,
    /// Operation requires a simulator handle created with `push3_open_simulator`.
    UnsupportedOnTransport = 6,
    /// An internal Rust panic was caught before crossing the FFI boundary.
    InternalPanic = 99,
}

/// Push 3 pad pressure / expression mode (`REQ-LIB-021`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push3AftertouchMode {
    /// Global Channel Aftertouch (`0xD0` on Channel 1).
    Channel = 0,
    /// Polyphonic Key Pressure (`0xA0` on Channel 1).
    Polyphonic = 1,
    /// Full Push 3 3D MPE (X pitch bend, Y `CC 74` slide, Z channel pressure on Ch `2..=16`).
    Mpe = 2,
}

impl From<Push3AftertouchMode> for AftertouchMode {
    fn from(value: Push3AftertouchMode) -> Self {
        match value {
            Push3AftertouchMode::Channel => Self::Channel,
            Push3AftertouchMode::Polyphonic => Self::Poly,
            Push3AftertouchMode::Mpe => Self::Mpe,
        }
    }
}

/// Push 3 per-pad MPE pitch bend axis (`SysEx 0x26 07 08 <mode> 00`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push3MpeBendMode {
    /// Per-pad pitch bend disabled (`0x00`).
    Off = 0,
    /// Vertical / Y-axis pitch bend (`0x01`).
    Vertical = 1,
    /// Horizontal / X-axis cross-pad pitch bend (`0x02`, ±48 semitones = 1 semitone/pad).
    Horizontal = 2,
}

impl From<Push3MpeBendMode> for MpeBendMode {
    fn from(value: Push3MpeBendMode) -> Self {
        match value {
            Push3MpeBendMode::Off => Self::Off,
            Push3MpeBendMode::Vertical => Self::Vertical,
            Push3MpeBendMode::Horizontal => Self::Horizontal,
        }
    }
}

/// Push 3 hardware LED animation mode (MIDI channel `0..=15` in Live Mode).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push3LedAnimation {
    /// Solid steady illumination.
    Solid = 0,
    /// 1/24th one-shot transition.
    OneShot24th = 1,
    /// 1/16th one-shot transition.
    OneShot16th = 2,
    /// 1/8th one-shot transition.
    OneShot8th = 3,
    /// Quarter-note one-shot transition.
    OneShotQuarter = 4,
    /// Half-note one-shot transition.
    OneShotHalf = 5,
    /// 1/24th smooth pulse.
    Pulse24th = 6,
    /// 1/16th smooth pulse.
    Pulse16th = 7,
    /// 1/8th smooth pulse.
    Pulse8th = 8,
    /// Quarter-note smooth pulse.
    PulseQuarter = 9,
    /// Half-note smooth pulse.
    PulseHalf = 10,
    /// 1/24th hard blink.
    Blink24th = 11,
    /// 1/16th hard blink.
    Blink16th = 12,
    /// 1/8th hard blink.
    Blink8th = 13,
    /// Quarter-note hard blink.
    BlinkQuarter = 14,
    /// Half-note hard blink.
    BlinkHalf = 15,
}

impl From<Push3LedAnimation> for LedAnimation {
    fn from(value: Push3LedAnimation) -> Self {
        match value {
            Push3LedAnimation::Solid => Self::Solid,
            Push3LedAnimation::OneShot24th => Self::OneShot24th,
            Push3LedAnimation::OneShot16th => Self::OneShot16th,
            Push3LedAnimation::OneShot8th => Self::OneShot8th,
            Push3LedAnimation::OneShotQuarter => Self::OneShotQuarter,
            Push3LedAnimation::OneShotHalf => Self::OneShotHalf,
            Push3LedAnimation::Pulse24th => Self::Pulse24th,
            Push3LedAnimation::Pulse16th => Self::Pulse16th,
            Push3LedAnimation::Pulse8th => Self::Pulse8th,
            Push3LedAnimation::PulseQuarter => Self::PulseQuarter,
            Push3LedAnimation::PulseHalf => Self::PulseHalf,
            Push3LedAnimation::Blink24th => Self::Blink24th,
            Push3LedAnimation::Blink16th => Self::Blink16th,
            Push3LedAnimation::Blink8th => Self::Blink8th,
            Push3LedAnimation::BlinkQuarter => Self::BlinkQuarter,
            Push3LedAnimation::BlinkHalf => Self::BlinkHalf,
        }
    }
}

/// Discriminant for [`Push3EventC`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push3EventKind {
    /// No event / uninitialized.
    None = 0,
    /// Pad pressed (`row`, `col`, `channel`, `value_f32` = attack velocity `0..=1`).
    PadPress = 1,
    /// Pad released (`row`, `col`, `channel`, `value_f32` = release velocity `0..=1`).
    PadRelease = 2,
    /// MPE per-voice horizontal pitch bend (`channel`, `value_f32` = `-1..=+1`, `raw_u16`).
    MpePitchBend = 3,
    /// MPE per-voice vertical slide (`channel`, `value_f32` = `0..=1`, `raw_u16`).
    MpeSlide = 4,
    /// MPE per-voice pressure (`channel`, `value_f32` = `0..=1`, `raw_u16`).
    MpePressure = 5,
    /// Non-MPE polyphonic pad aftertouch (`row`, `col`, `value_f32` = `0..=1`).
    PadPolyAftertouch = 6,
    /// Non-MPE global channel aftertouch (`value_f32` = `0..=1`).
    ChannelAftertouch = 7,
    /// Rotary encoder rotated (`index` = `0..=7` main, `8` master, `9` tempo; `delta`).
    EncoderTurn = 8,
    /// Rotary encoder capacitive touch (`index` = `0..=7` main, `8` master, `9` tempo; `pressed`).
    EncoderTouch = 9,
    /// Push 3 Jog Wheel rotated (`delta`).
    JogWheelRotate = 10,
    /// Push 3 Jog Wheel capacitive touch (`pressed`).
    JogWheelTouch = 11,
    /// Push 3 Jog Wheel clicked (`pressed`).
    JogWheelPress = 12,
    /// Push 3 Jog Wheel tilted left (`pressed`).
    JogWheelTiltLeft = 13,
    /// Push 3 Jog Wheel tilted right (`pressed`).
    JogWheelTiltRight = 14,
    /// Physical hardware button (`cc`, `pressed`).
    Button = 15,
    /// Touchstrip capacitive touch (`pressed`).
    TouchstripTouch = 16,
    /// Touchstrip position (`value_f32` = `-1..=+1`, `raw_u16`).
    TouchstripMove = 17,
}

/// Plain-old-data C11 representation of a decoded [`Push3Event`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Push3EventC {
    /// Event discriminant.
    pub kind: Push3EventKind,
    /// Pad row (`0..=7`, bottom to top) for pad events.
    pub row: u8,
    /// Pad column (`0..=7`, left to right) for pad events.
    pub col: u8,
    /// 1-based MIDI channel (`1..=16`) for pad / MPE events.
    pub channel: u8,
    /// Hardware CC number for button events (`Push3Button::to_cc`).
    pub cc: u8,
    /// Encoder index (`0..=7` main encoders, `8` master, `9` tempo).
    pub index: u8,
    /// Signed relative detent delta for encoders and Jog Wheel.
    pub delta: i8,
    /// Pressed or touched boolean for buttons, capacitive touch, and Jog Wheel switches.
    pub pressed: bool,
    /// Raw 7-bit or 14-bit MIDI value for MPE / touchstrip events.
    pub raw_u16: u16,
    /// Normalized floating-point value (`0.0..=1.0` or `-1.0..=+1.0`).
    pub value_f32: f32,
}

impl Default for Push3EventC {
    fn default() -> Self {
        Self {
            kind: Push3EventKind::None,
            row: 0,
            col: 0,
            channel: 0,
            cc: 0,
            index: 0,
            delta: 0,
            pressed: false,
            raw_u16: 0,
            value_f32: 0.0,
        }
    }
}

fn encoder_index(enc: Push3Encoder) -> u8 {
    match enc {
        Push3Encoder::Main(i) => i,
        Push3Encoder::Master => 8,
        Push3Encoder::Tempo => 9,
    }
}

#[allow(clippy::too_many_lines)]
fn map_event_to_c(event: &Push3Event) -> Option<Push3EventC> {
    let mut c = Push3EventC::default();
    match *event {
        Push3Event::PadPress {
            pad,
            velocity,
            channel,
        } => {
            c.kind = Push3EventKind::PadPress;
            c.row = pad.row();
            c.col = pad.col();
            c.channel = channel;
            c.value_f32 = velocity;
        }
        Push3Event::PadRelease {
            pad,
            release_velocity,
            channel,
        } => {
            c.kind = Push3EventKind::PadRelease;
            c.row = pad.row();
            c.col = pad.col();
            c.channel = channel;
            c.value_f32 = release_velocity;
        }
        Push3Event::MpePitchBend {
            channel,
            raw_14bit,
            normalized,
        } => {
            c.kind = Push3EventKind::MpePitchBend;
            c.channel = channel;
            c.raw_u16 = raw_14bit;
            c.value_f32 = normalized;
        }
        Push3Event::MpeSlide {
            channel,
            raw_7bit,
            normalized,
        } => {
            c.kind = Push3EventKind::MpeSlide;
            c.channel = channel;
            c.raw_u16 = u16::from(raw_7bit);
            c.value_f32 = normalized;
        }
        Push3Event::MpePressure {
            channel,
            raw_7bit,
            normalized,
        } => {
            c.kind = Push3EventKind::MpePressure;
            c.channel = channel;
            c.raw_u16 = u16::from(raw_7bit);
            c.value_f32 = normalized;
        }
        Push3Event::PadPolyAftertouch { pad, pressure } => {
            c.kind = Push3EventKind::PadPolyAftertouch;
            c.row = pad.row();
            c.col = pad.col();
            c.value_f32 = pressure;
        }
        Push3Event::ChannelAftertouch { pressure } => {
            c.kind = Push3EventKind::ChannelAftertouch;
            c.value_f32 = pressure;
        }
        Push3Event::EncoderTurn { encoder, delta } => {
            c.kind = Push3EventKind::EncoderTurn;
            c.index = encoder_index(encoder);
            c.delta = delta;
        }
        Push3Event::EncoderTouch { encoder, touched } => {
            c.kind = Push3EventKind::EncoderTouch;
            c.index = encoder_index(encoder);
            c.pressed = touched;
        }
        Push3Event::JogWheelRotate { delta } => {
            c.kind = Push3EventKind::JogWheelRotate;
            c.delta = delta;
        }
        Push3Event::JogWheelTouch { touched } => {
            c.kind = Push3EventKind::JogWheelTouch;
            c.pressed = touched;
        }
        Push3Event::JogWheelPress { pressed } => {
            c.kind = Push3EventKind::JogWheelPress;
            c.pressed = pressed;
        }
        Push3Event::JogWheelTiltLeft { pressed } => {
            c.kind = Push3EventKind::JogWheelTiltLeft;
            c.pressed = pressed;
        }
        Push3Event::JogWheelTiltRight { pressed } => {
            c.kind = Push3EventKind::JogWheelTiltRight;
            c.pressed = pressed;
        }
        Push3Event::Button { button, pressed } => {
            c.kind = Push3EventKind::Button;
            c.cc = button.to_cc();
            c.pressed = pressed;
        }
        Push3Event::TouchstripTouch { touched } => {
            c.kind = Push3EventKind::TouchstripTouch;
            c.pressed = touched;
        }
        Push3Event::TouchstripMove {
            raw_14bit,
            normalized,
        } => {
            c.kind = Push3EventKind::TouchstripMove;
            c.raw_u16 = raw_14bit;
            c.value_f32 = normalized;
        }
        Push3Event::ActiveSensing | Push3Event::SysEx(_) => return None,
    }
    Some(c)
}

fn map_error(err: &Push3Error) -> Push3Status {
    match err {
        Push3Error::DeviceNotFound => Push3Status::DeviceNotFound,
        Push3Error::DeviceBusy => Push3Status::DeviceBusy,
        Push3Error::InvalidRgbaBufferLength { .. }
        | Push3Error::InvalidWireBufferLength { .. }
        | Push3Error::InvalidSysEx(_) => Push3Status::InvalidArgument,
        Push3Error::TransportIo(_) => Push3Status::IoError,
    }
}

fn ffi_guard<F>(f: F) -> Push3Status
where
    F: FnOnce() -> Push3Status,
{
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(Push3Status::InternalPanic)
}

/// Opaque session handle owned by C/C++ callers (`push3_open_*` / `push3_close`).
#[derive(Debug)]
pub struct Push3Handle {
    session: Push3Session,
    simulator: Option<SimulatorHandle>,
    pending_events: VecDeque<Push3EventC>,
    drain_scratch: Vec<Push3Event>,
}

/// Opens a direct hardware session to a connected Ableton Push 3 Controller over native USB + MIDI.
///
/// # Safety
/// `out_handle` must be a valid, non-null, writable pointer. The returned handle must later be
/// freed exactly once via [`push3_close`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_open_direct(out_handle: *mut *mut Push3Handle) -> Push3Status {
    ffi_guard(|| {
        if out_handle.is_null() {
            return Push3Status::NullPointer;
        }
        match Push3Session::open_direct(SessionConfig::default()) {
            Ok(session) => {
                let boxed = Box::new(Push3Handle {
                    session,
                    simulator: None,
                    pending_events: VecDeque::with_capacity(64),
                    drain_scratch: Vec::with_capacity(64),
                });
                // SAFETY: caller guarantees `out_handle` is valid & writable (non-null checked above).
                unsafe {
                    *out_handle = Box::into_raw(boxed);
                }
                Push3Status::Ok
            }
            Err(err) => map_error(&err),
        }
    })
}

/// Opens an in-memory simulated Push 3 session for headless C/C++ integration tests.
///
/// # Safety
/// `out_handle` must be a valid, non-null, writable pointer. The returned handle must later be
/// freed exactly once via [`push3_close`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_open_simulator(out_handle: *mut *mut Push3Handle) -> Push3Status {
    ffi_guard(|| {
        if out_handle.is_null() {
            return Push3Status::NullPointer;
        }
        let (sim, display, midi) = SimulatorHandle::new_pair();
        match Push3Session::start(Box::new(display), Box::new(midi), SessionConfig::default()) {
            Ok(session) => {
                let boxed = Box::new(Push3Handle {
                    session,
                    simulator: Some(sim),
                    pending_events: VecDeque::with_capacity(64),
                    drain_scratch: Vec::with_capacity(64),
                });
                // SAFETY: caller guarantees `out_handle` is valid & writable (non-null checked above).
                unsafe {
                    *out_handle = Box::into_raw(boxed);
                }
                Push3Status::Ok
            }
            Err(err) => map_error(&err),
        }
    })
}

/// Closes a [`Push3Handle`], stops its background display thread, and frees all memory.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
/// `handle` must be `NULL` or a pointer returned by [`push3_open_direct`] / [`push3_open_simulator`]
/// that has not yet been closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_close(handle: *mut Push3Handle) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !handle.is_null() {
            // SAFETY: caller transfers ownership of a live `Box::into_raw` handle once.
            unsafe {
                drop(Box::from_raw(handle));
            }
        }
    }));
}

/// Submits a `960x160` `RGBA8888` framebuffer (`len == 614400`) to the background 60 fps thread.
///
/// # Safety
/// `handle` must be a valid handle; `rgba_ptr` must point to at least `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_submit_rgba(
    handle: *mut Push3Handle,
    rgba_ptr: *const u8,
    len: usize,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() || rgba_ptr.is_null() {
            return Push3Status::NullPointer;
        }
        if len != RGBA_FRAME_BYTES {
            return Push3Status::InvalidArgument;
        }
        // SAFETY: `handle` and `rgba_ptr[..len]` are validated non-null and exact frame size.
        let (h, rgba) = unsafe { (&*handle, slice::from_raw_parts(rgba_ptr, len)) };
        match h.session.submit_rgba(rgba) {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Sets a pad LED color (`row` `0..=7`, `col` `0..=7`) in the dirty-diff shadow buffer.
/// Call [`push3_flush_leds`] to transmit changes to hardware.
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_pad_led(
    handle: *mut Push3Handle,
    row: u8,
    col: u8,
    color_index: u8,
    animation: Push3LedAnimation,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        let Some(pad) = PadCoord::new(row, col) else {
            return Push3Status::InvalidArgument;
        };
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        h.session
            .leds_mut()
            .set_pad(pad, LedColor::animated(color_index, animation.into()));
        Push3Status::Ok
    })
}

/// Sets a physical button LED color by Push 3 CC number in the dirty-diff shadow buffer.
/// Call [`push3_flush_leds`] to transmit changes to hardware.
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_button_led(
    handle: *mut Push3Handle,
    cc: u8,
    color_index: u8,
    animation: Push3LedAnimation,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        let Some(btn) = Push3Button::from_cc(cc) else {
            return Push3Status::InvalidArgument;
        };
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        h.session
            .leds_mut()
            .set_button(btn, LedColor::animated(color_index, animation.into()));
        Push3Status::Ok
    })
}

/// Turns off all pad and button LEDs in the shadow buffer (call [`push3_flush_leds`] to send).
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_clear_leds(handle: *mut Push3Handle) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        h.session.leds_mut().clear_all();
        Push3Status::Ok
    })
}

/// Flushes dirty LED updates over MIDI; optionally writes the packet count into `out_sent`.
///
/// # Safety
/// `handle` must be a valid live handle. `out_sent` may be `NULL` or a valid writable pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_flush_leds(
    handle: *mut Push3Handle,
    out_sent: *mut usize,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h.session.flush_leds() {
            Ok(sent) => {
                if !out_sent.is_null() {
                    // SAFETY: `out_sent` is non-null and caller guarantees writability.
                    unsafe {
                        *out_sent = sent;
                    }
                }
                Push3Status::Ok
            }
            Err(err) => map_error(&err),
        }
    })
}

/// Pops the next decoded hardware event into `out_event`.
///
/// Returns `true` if an event was written, or `false` if no events are currently queued.
///
/// # Safety
/// `handle` must be a valid live handle and `out_event` must be a valid writable pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_poll_event(
    handle: *mut Push3Handle,
    out_event: *mut Push3EventC,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() || out_event.is_null() {
            return false;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        if h.pending_events.is_empty() {
            h.drain_scratch.clear();
            h.session.drain_events(&mut h.drain_scratch);
            for ev in &h.drain_scratch {
                if let Some(mapped) = map_event_to_c(ev) {
                    h.pending_events.push_back(mapped);
                }
            }
        }
        if let Some(ev) = h.pending_events.pop_front() {
            // SAFETY: `out_event` is validated non-null and writable.
            unsafe {
                *out_event = ev;
            }
            true
        } else {
            false
        }
    }))
    .unwrap_or(false)
}

/// Sets Push 3 LCD backlight brightness (`0..=255`).
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_display_brightness(
    handle: *mut Push3Handle,
    brightness: u8,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h.session.set_display_brightness(brightness) {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Sets Push 3 LED brightness (`0..=127`).
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_led_brightness(
    handle: *mut Push3Handle,
    brightness: u8,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h.session.set_led_brightness(brightness) {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Switches Push 3 pad pressure / expression mode (`Channel`, `Polyphonic`, or `Mpe`).
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_aftertouch_mode(
    handle: *mut Push3Handle,
    mode: Push3AftertouchMode,
    per_pad_pitch_bend: bool,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h
            .session
            .set_aftertouch_mode(mode.into(), per_pad_pitch_bend)
        {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Configures Push 3's per-pad MPE pitch bend axis (`Off`, `Vertical`, or `Horizontal`).
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_mpe_bend_mode(
    handle: *mut Push3Handle,
    mode: Push3MpeBendMode,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h.session.send_raw_midi(&set_mpe_bend_mode(mode.into())) {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Programs a custom 24-bit RGB color into Push 3's hardware LED palette (`entry_index` `0..=127`).
/// Call [`push3_reapply_palette`] after updating entries to make changes visible immediately.
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_set_palette_entry(
    handle: *mut Push3Handle,
    entry_index: u8,
    r: u8,
    g: u8,
    b: u8,
    white: u8,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h
            .session
            .set_palette_entry(entry_index, Rgb8::new(r, g, b), white)
        {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Commits previously uploaded custom LED palette entries immediately (`SysEx 0x05`).
///
/// # Safety
/// `handle` must be a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_reapply_palette(handle: *mut Push3Handle) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        // SAFETY: caller guarantees exclusive access to a live `Push3Handle`.
        let h = unsafe { &mut *handle };
        match h.session.reapply_palette() {
            Ok(()) => Push3Status::Ok,
            Err(err) => map_error(&err),
        }
    })
}

/// Returns total display frames transmitted by the session's background thread (`0` if `handle` is `NULL`).
///
/// # Safety
/// `handle` must be `NULL` or a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_frames_sent(handle: *const Push3Handle) -> u64 {
    catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return 0;
        }
        // SAFETY: caller guarantees shared access to a live `Push3Handle`.
        unsafe { &*handle }.session.frames_sent()
    }))
    .unwrap_or(0)
}

/// Returns `true` if the display transport is currently healthy and connected.
///
/// # Safety
/// `handle` must be `NULL` or a valid live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_is_connected(handle: *const Push3Handle) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return false;
        }
        // SAFETY: caller guarantees shared access to a live `Push3Handle`.
        unsafe { &*handle }.session.connection_state() == ConnectionState::Connected
    }))
    .unwrap_or(false)
}

/// Injects a synthetic button press/release into a simulator handle (for headless C/C++ tests).
///
/// # Safety
/// `handle` must be a valid handle created via [`push3_open_simulator`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_sim_inject_button(
    handle: *mut Push3Handle,
    cc: u8,
    pressed: bool,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        let Some(btn) = Push3Button::from_cc(cc) else {
            return Push3Status::InvalidArgument;
        };
        // SAFETY: caller guarantees valid access to a live `Push3Handle`.
        let h = unsafe { &*handle };
        let Some(ref sim) = h.simulator else {
            return Push3Status::UnsupportedOnTransport;
        };
        sim.inject_button(btn, pressed);
        Push3Status::Ok
    })
}

/// Injects a synthetic pad press/release into a simulator handle (for headless C/C++ tests).
///
/// # Safety
/// `handle` must be a valid handle created via [`push3_open_simulator`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push3_sim_inject_pad(
    handle: *mut Push3Handle,
    row: u8,
    col: u8,
    velocity_u7: u8,
) -> Push3Status {
    ffi_guard(|| {
        if handle.is_null() {
            return Push3Status::NullPointer;
        }
        let Some(pad) = PadCoord::new(row, col) else {
            return Push3Status::InvalidArgument;
        };
        // SAFETY: caller guarantees valid access to a live `Push3Handle`.
        let h = unsafe { &*handle };
        let Some(ref sim) = h.simulator else {
            return Push3Status::UnsupportedOnTransport;
        };
        sim.inject_pad(pad, velocity_u7);
        Push3Status::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn null_pointers_return_clean_status_without_panicking() {
        unsafe {
            assert_eq!(
                push3_open_simulator(ptr::null_mut()),
                Push3Status::NullPointer
            );
            assert_eq!(
                push3_submit_rgba(ptr::null_mut(), ptr::null(), RGBA_FRAME_BYTES),
                Push3Status::NullPointer
            );
            assert_eq!(
                push3_set_pad_led(ptr::null_mut(), 0, 0, 127, Push3LedAnimation::Solid),
                Push3Status::NullPointer
            );
            assert_eq!(
                push3_flush_leds(ptr::null_mut(), ptr::null_mut()),
                Push3Status::NullPointer
            );
            assert!(!push3_poll_event(ptr::null_mut(), ptr::null_mut()));
            assert_eq!(push3_frames_sent(ptr::null()), 0);
            assert!(!push3_is_connected(ptr::null()));
            push3_close(ptr::null_mut());
        }
    }

    #[test]
    fn simulator_round_trip_through_c_abi() {
        unsafe {
            let mut handle: *mut Push3Handle = ptr::null_mut();
            assert_eq!(push3_open_simulator(&raw mut handle), Push3Status::Ok);
            assert!(!handle.is_null());
            assert!(push3_is_connected(handle));

            // Invalid RGBA length rejected cleanly
            let small = [0u8; 16];
            assert_eq!(
                push3_submit_rgba(handle, small.as_ptr(), small.len()),
                Push3Status::InvalidArgument
            );

            // Valid RGBA frame submitted and streamed
            let rgba = vec![0x80u8; RGBA_FRAME_BYTES];
            assert_eq!(
                push3_submit_rgba(handle, rgba.as_ptr(), rgba.len()),
                Push3Status::Ok
            );
            thread::sleep(Duration::from_millis(50));
            assert!(push3_frames_sent(handle) >= 1);

            // LED updates + validation
            assert_eq!(
                push3_set_pad_led(handle, 8, 0, 127, Push3LedAnimation::Solid),
                Push3Status::InvalidArgument
            );
            assert_eq!(
                push3_set_pad_led(handle, 3, 4, 45, Push3LedAnimation::Pulse8th),
                Push3Status::Ok
            );
            assert_eq!(
                push3_set_button_led(handle, 85, 122, Push3LedAnimation::Solid),
                Push3Status::Ok
            );
            let mut sent = 0usize;
            assert_eq!(push3_flush_leds(handle, &raw mut sent), Push3Status::Ok);
            assert!(sent >= 2);

            // Inject synthetic events and poll via C ABI
            assert_eq!(push3_sim_inject_button(handle, 85, true), Push3Status::Ok);
            assert_eq!(push3_sim_inject_pad(handle, 2, 5, 100), Push3Status::Ok);

            let mut ev = Push3EventC::default();
            assert!(push3_poll_event(handle, &raw mut ev));
            assert_eq!(ev.kind, Push3EventKind::Button);
            assert_eq!(ev.cc, 85);
            assert!(ev.pressed);

            assert!(push3_poll_event(handle, &raw mut ev));
            assert_eq!(ev.kind, Push3EventKind::PadPress);
            assert_eq!(ev.row, 2);
            assert_eq!(ev.col, 5);
            assert!(ev.value_f32 > 0.7);

            assert!(!push3_poll_event(handle, &raw mut ev));

            // Custom RGB palette + MPE bend mode over C ABI
            assert_eq!(
                push3_set_palette_entry(handle, 100, 255, 0, 170, 0),
                Push3Status::Ok
            );
            assert_eq!(push3_reapply_palette(handle), Push3Status::Ok);
            assert_eq!(
                push3_set_mpe_bend_mode(handle, Push3MpeBendMode::Horizontal),
                Push3Status::Ok
            );

            push3_close(handle);
        }
    }
}
