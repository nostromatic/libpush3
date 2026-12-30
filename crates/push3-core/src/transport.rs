//! Pluggable Push 3 display & MIDI transport traits plus `SimulatorTransport` and native
//! `DirectUsbMidiTransport` (`nusb` + `midir`) implementations (`REQ-LIB-001..004`, `REQ-LIB-030`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::constants::{
    DISPLAY_XOR_MASK, RGBA_FRAME_BYTES, WIRE_ACTIVE_LINE_BYTES, WIRE_LINE_STRIDE_BYTES,
};
use crate::controls::{PadCoord, Push3Button, Push3Event};
use crate::display::DisplayWireFrame;
use crate::error::Push3Error;
use crate::led::{LedAnimation, LedColor};

/// High-level hardware transport connection state (`REQ-LIB-004`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    /// No Push 3 Controller connected.
    Disconnected,
    /// Opening USB display interface and MIDI ports.
    Connecting,
    /// Connected and streaming cleanly.
    Connected,
    /// Push 3 is present, but exclusively held by another application (e.g., Ableton Live).
    Busy,
}

/// Abstract display transport sending encoded `960x160` Push 3 frames (`REQ-LIB-030`).
pub trait DisplayTransport: Send {
    /// Transmits a complete frame (discrete 16-byte header + 327,680-byte payload).
    ///
    /// # Errors
    /// Returns [`Push3Error::DeviceBusy`] or [`Push3Error::TransportIo`] if USB I/O fails.
    fn send_frame(&mut self, frame: &DisplayWireFrame) -> Result<(), Push3Error>;
}

/// Abstract bidirectional MIDI/`SysEx` transport (`REQ-LIB-030`).
pub trait MidiTransport: Send {
    /// Sends a raw MIDI or `SysEx` packet to Push 3.
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] on write failure.
    fn send_midi(&mut self, msg: &[u8]) -> Result<(), Push3Error>;

    /// Drains any pending incoming raw MIDI/`SysEx` packets into `out`.
    fn drain_incoming(&mut self, out: &mut Vec<Vec<u8>>);
}

/// Selects the Push 3 Live MIDI port index from a list of OS MIDI port names
/// (Windows `Ableton Push 3 MIDI` vs `MIDIIN2`/`MIDIOUT2`, macOS `Live Port` vs `User`/`External`).
///
/// # Errors
/// Returns [`Push3Error::DeviceNotFound`] if no matching Push 3 MIDI port exists.
pub fn pick_push3_live_port_index(
    names: &[String],
    override_substr: Option<&str>,
) -> Result<usize, Push3Error> {
    if let Some(sub) = override_substr {
        let needle = sub.to_ascii_lowercase();
        return names
            .iter()
            .position(|n| n.to_ascii_lowercase().contains(&needle))
            .ok_or(Push3Error::DeviceNotFound);
    }

    if let Some(idx) = names.iter().position(|n| {
        let lower = n.to_ascii_lowercase();
        lower.contains("push 3")
            && !lower.contains("user")
            && !lower.contains("external")
            && !lower.contains("midiin2")
            && !lower.contains("midiout2")
            && !lower.contains("midiin3")
            && !lower.contains("midiout3")
    }) {
        return Ok(idx);
    }

    names
        .iter()
        .position(|n| n.to_ascii_lowercase().contains("push"))
        .ok_or(Push3Error::DeviceNotFound)
}

// ============================================================================
// In-Memory Simulator Transport (Headless TDD + Desktop `push3-sim` Backing)
// ============================================================================

/// Shared live state of a virtual Push 3 hardware unit (for tests and `push3-sim`).
#[derive(Debug)]
pub struct SimulatorState {
    /// Latest decoded `960x160` RGBA8888 frame received over the simulated display endpoint.
    pub lcd_rgba: Vec<u8>,
    /// Total frames received by the simulated display.
    pub frame_count: u64,
    /// Current simulated LED colors for all 64 pads (`0..64`).
    pub pad_leds: [LedColor; 64],
    /// Current simulated LED colors for all 128 CC buttons.
    pub button_leds: [LedColor; 128],
    /// Raw MIDI/`SysEx` packets sent *to* the simulated Push 3.
    pub sent_midi: Vec<Vec<u8>>,
    /// Queued raw MIDI packets injected *from* the simulated Push 3 toward the host.
    pub incoming_midi: VecDeque<Vec<u8>>,
    /// Optional fault injection to test disconnect / busy recovery.
    pub inject_display_error: Option<Push3Error>,
}

impl Default for SimulatorState {
    fn default() -> Self {
        Self {
            lcd_rgba: vec![0u8; RGBA_FRAME_BYTES],
            frame_count: 0,
            pad_leds: [LedColor::OFF; 64],
            button_leds: [LedColor::OFF; 128],
            sent_midi: Vec::new(),
            incoming_midi: VecDeque::new(),
            inject_display_error: None,
        }
    }
}

/// Thread-safe handle allowing tests or `push3-sim` to inspect the virtual LCD/LEDs and inject events.
#[derive(Debug, Clone, Default)]
pub struct SimulatorHandle {
    state: Arc<Mutex<SimulatorState>>,
}

impl SimulatorHandle {
    /// Creates a new simulator handle and matching `(SimulatorDisplay, SimulatorMidi)` pair.
    pub fn new_pair() -> (Self, SimulatorDisplay, SimulatorMidi) {
        let handle = Self::default();
        let display = SimulatorDisplay {
            state: handle.state.clone(),
        };
        let midi = SimulatorMidi {
            state: handle.state.clone(),
        };
        (handle, display, midi)
    }

    /// Injects a raw MIDI/`SysEx` packet as if the physical Push 3 sent it.
    pub fn inject_raw_midi(&self, msg: Vec<u8>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.incoming_midi.push_back(msg);
        }
    }

    /// Injects a strongly typed button press/release into the simulated Push 3.
    pub fn inject_button(&self, button: Push3Button, pressed: bool) {
        self.inject_raw_midi(vec![0xB0, button.to_cc(), if pressed { 127 } else { 0 }]);
    }

    /// Injects a pad press/release into the simulated Push 3.
    pub fn inject_pad(&self, pad: PadCoord, velocity_u7: u8) {
        self.inject_raw_midi(vec![0x90, pad.to_note(), velocity_u7 & 0x7F]);
    }

    /// Injects a simulated [`Push3Event`] (convenience for encoders, jog wheel, pads, buttons).
    pub fn inject_event(&self, event: &Push3Event) {
        match *event {
            Push3Event::Button { button, pressed } => self.inject_button(button, pressed),
            Push3Event::PadPress { pad, velocity, .. } => {
                #[allow(clippy::cast_sign_loss)]
                let v = (velocity.clamp(0.0, 1.0) * 127.0) as u8;
                self.inject_pad(pad, v.max(1));
            }
            Push3Event::PadRelease { pad, .. } => self.inject_pad(pad, 0),
            Push3Event::JogWheelRotate { delta } => {
                let raw = delta.cast_unsigned() & 0x7F;
                self.inject_raw_midi(vec![0xB0, 70, raw]);
            }
            Push3Event::EncoderTurn { encoder, delta } => {
                let raw = delta.cast_unsigned() & 0x7F;
                self.inject_raw_midi(vec![0xB0, encoder.to_cc(), raw]);
            }
            _ => {}
        }
    }

    /// Reads the total number of frames rendered to the simulated LCD.
    pub fn frame_count(&self) -> u64 {
        self.state.lock().map_or(0, |s| s.frame_count)
    }

    /// Copies the latest `960x160` RGBA8888 LCD frame out of the simulator.
    pub fn snapshot_lcd_rgba(&self) -> Vec<u8> {
        self.state
            .lock()
            .map_or_else(|_| vec![0u8; RGBA_FRAME_BYTES], |s| s.lcd_rgba.clone())
    }

    /// Reads the current simulated LED color for a pad.
    pub fn pad_led(&self, pad: PadCoord) -> LedColor {
        self.state
            .lock()
            .map_or(LedColor::OFF, |s| s.pad_leds[pad.index()])
    }

    /// Reads the current simulated LED color for a button.
    pub fn button_led(&self, button: Push3Button) -> LedColor {
        self.state.lock().map_or(LedColor::OFF, |s| {
            s.button_leds[usize::from(button.to_cc())]
        })
    }

    /// Configures a one-shot or persistent display error for hotplug/busy fault-injection tests.
    pub fn set_display_error(&self, err: Option<Push3Error>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.inject_display_error = err;
        }
    }
}

/// In-memory [`DisplayTransport`] decoding wire frames back to `RGBA8888` for inspection & `push3-sim`.
#[derive(Debug)]
pub struct SimulatorDisplay {
    state: Arc<Mutex<SimulatorState>>,
}

impl DisplayTransport for SimulatorDisplay {
    fn send_frame(&mut self, frame: &DisplayWireFrame) -> Result<(), Push3Error> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| Push3Error::TransportIo("simulator lock poisoned".to_string()))?;

        if let Some(ref err) = guard.inject_display_error {
            return Err(match err {
                Push3Error::DeviceBusy => Push3Error::DeviceBusy,
                Push3Error::DeviceNotFound => Push3Error::DeviceNotFound,
                other => Push3Error::TransportIo(other.to_string()),
            });
        }

        // Un-XOR and unpack BGR565 wire payload back into RGBA8888 so `push3-sim` verifies the real wire codec!
        let wire = frame.payload();
        for (y, (wire_row, rgba_row)) in wire
            .as_chunks::<WIRE_LINE_STRIDE_BYTES>()
            .0
            .iter()
            .zip(guard.lcd_rgba.as_chunks_mut::<{ 960 * 4 }>().0.iter_mut())
            .enumerate()
        {
            let _ = y;
            for (x, (px_wire, px_rgba)) in wire_row[..WIRE_ACTIVE_LINE_BYTES]
                .as_chunks::<2>()
                .0
                .iter()
                .zip(rgba_row.as_chunks_mut::<4>().0.iter_mut())
                .enumerate()
            {
                let offset = x * 2;
                let lo = px_wire[0] ^ DISPLAY_XOR_MASK[offset & 3];
                let hi = px_wire[1] ^ DISPLAY_XOR_MASK[(offset + 1) & 3];
                let packed = u16::from_le_bytes([lo, hi]);
                let r = ((packed & 0x001F) as u8) << 3;
                let g = (((packed >> 5) & 0x003F) as u8) << 2;
                let b = (((packed >> 11) & 0x001F) as u8) << 3;
                px_rgba.copy_from_slice(&[r, g, b, 255]);
            }
        }

        guard.frame_count += 1;
        Ok(())
    }
}

/// In-memory [`MidiTransport`] mirroring LED updates and forwarding injected events.
#[derive(Debug)]
pub struct SimulatorMidi {
    state: Arc<Mutex<SimulatorState>>,
}

impl MidiTransport for SimulatorMidi {
    fn send_midi(&mut self, msg: &[u8]) -> Result<(), Push3Error> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| Push3Error::TransportIo("simulator lock poisoned".to_string()))?;

        if msg.len() == 3 {
            let status = msg[0] & 0xF0;
            let anim = match msg[0] & 0x0F {
                0 => LedAnimation::Solid,
                1 => LedAnimation::OneShot24th,
                2 => LedAnimation::OneShot16th,
                3 => LedAnimation::OneShot8th,
                4 => LedAnimation::OneShotQuarter,
                5 => LedAnimation::OneShotHalf,
                6 => LedAnimation::Pulse24th,
                7 => LedAnimation::Pulse16th,
                8 => LedAnimation::Pulse8th,
                9 => LedAnimation::PulseQuarter,
                10 => LedAnimation::PulseHalf,
                11 => LedAnimation::Blink24th,
                12 => LedAnimation::Blink16th,
                13 => LedAnimation::Blink8th,
                14 => LedAnimation::BlinkQuarter,
                _ => LedAnimation::BlinkHalf,
            };
            let color = LedColor::animated(msg[2], anim);
            if status == 0x90
                && let Some(pad) = PadCoord::from_note(msg[1])
            {
                guard.pad_leds[pad.index()] = color;
            } else if status == 0xB0 {
                guard.button_leds[usize::from(msg[1] & 0x7F)] = color;
            }
        }
        guard.sent_midi.push(msg.to_vec());
        Ok(())
    }

    fn drain_incoming(&mut self, out: &mut Vec<Vec<u8>>) {
        if let Ok(mut guard) = self.state.lock() {
            while let Some(pkt) = guard.incoming_midi.pop_front() {
                out.push(pkt);
            }
        }
    }
}

// ============================================================================
// Direct Native USB Display (`nusb`) & MIDI (`midir`) Backends
// ============================================================================

#[cfg(feature = "direct-usb")]
mod direct {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
    use nusb::MaybeFuture;
    use nusb::transfer::{Bulk, Out};

    use super::{DisplayTransport, MidiTransport, pick_push3_live_port_index};
    use crate::constants::{
        ABLETON_VID, DISPLAY_BULK_OUT_ENDPOINT, DISPLAY_INTERFACE_INDEX, PUSH3_PID,
    };
    use crate::display::DisplayWireFrame;
    use crate::error::Push3Error;

    /// Direct native OS USB Display transport (`nusb` -> `WinUSB` / `IOKit` / `usbdevfs`).
    pub struct DirectUsbDisplay {
        writer: nusb::io::EndpointWrite<Bulk>,
        _interface: nusb::Interface,
        _device: nusb::Device,
    }

    impl std::fmt::Debug for DirectUsbDisplay {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("DirectUsbDisplay")
                .field("interface", &DISPLAY_INTERFACE_INDEX)
                .field("endpoint", &DISPLAY_BULK_OUT_ENDPOINT)
                .finish_non_exhaustive()
        }
    }

    impl DirectUsbDisplay {
        /// Opens Push 3 Controller (`VID 0x2982`, `PID 0x1969`), claims Interface `0`, and
        /// prepares Bulk OUT endpoint `0x01`.
        ///
        /// # Errors
        /// Returns [`Push3Error::DeviceNotFound`], [`Push3Error::DeviceBusy`], or [`Push3Error::TransportIo`].
        pub fn open() -> Result<Self, Push3Error> {
            let dev_info = nusb::list_devices()
                .wait()
                .map_err(|e| Push3Error::TransportIo(e.to_string()))?
                .find(|d| d.vendor_id() == ABLETON_VID && d.product_id() == PUSH3_PID)
                .ok_or(Push3Error::DeviceNotFound)?;

            let device = dev_info.open().wait().map_err(|e| {
                let msg = e.to_string();
                if msg.to_ascii_lowercase().contains("access")
                    || msg.to_ascii_lowercase().contains("busy")
                {
                    Push3Error::DeviceBusy
                } else {
                    Push3Error::TransportIo(msg)
                }
            })?;

            let interface = device
                .claim_interface(DISPLAY_INTERFACE_INDEX)
                .wait()
                .map_err(|e| {
                    let msg = e.to_string();
                    if msg.to_ascii_lowercase().contains("busy")
                        || msg.to_ascii_lowercase().contains("access")
                    {
                        Push3Error::DeviceBusy
                    } else {
                        Push3Error::TransportIo(msg)
                    }
                })?;

            let endpoint = interface
                .endpoint::<Bulk, Out>(DISPLAY_BULK_OUT_ENDPOINT)
                .map_err(|e| Push3Error::TransportIo(e.to_string()))?;
            let writer = endpoint.writer(16384);

            Ok(Self {
                writer,
                _interface: interface,
                _device: device,
            })
        }
    }

    impl DisplayTransport for DirectUsbDisplay {
        fn send_frame(&mut self, frame: &DisplayWireFrame) -> Result<(), Push3Error> {
            // Discrete 16-byte short USB bulk packet sync header, followed by 327,680-byte payload.
            self.writer
                .write_all(frame.header())
                .and_then(|()| self.writer.flush())
                .and_then(|()| self.writer.write_all(frame.payload()))
                .and_then(|()| self.writer.flush())
                .map_err(|e| Push3Error::TransportIo(e.to_string()))
        }
    }

    /// Direct OS MIDI transport (`midir`) targeting Push 3's Live Port.
    pub struct DirectMidi {
        _in_conn: MidiInputConnection<()>,
        out_conn: MidiOutputConnection,
        incoming: Arc<Mutex<Vec<Vec<u8>>>>,
        port_name: String,
    }

    impl std::fmt::Debug for DirectMidi {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("DirectMidi")
                .field("port_name", &self.port_name)
                .finish_non_exhaustive()
        }
    }

    impl DirectMidi {
        /// Opens Push 3's Live MIDI IN & OUT ports via `midir`.
        ///
        /// # Errors
        /// Returns [`Push3Error::DeviceNotFound`] or [`Push3Error::TransportIo`].
        pub fn open(override_substr: Option<&str>) -> Result<Self, Push3Error> {
            let mut midi_in = MidiInput::new("libpush3-in")
                .map_err(|e| Push3Error::TransportIo(e.to_string()))?;
            midi_in.ignore(Ignore::None);
            let in_ports = midi_in.ports();
            let in_names: Vec<String> = in_ports
                .iter()
                .map(|p| midi_in.port_name(p).unwrap_or_default())
                .collect();
            let in_idx = pick_push3_live_port_index(&in_names, override_substr)?;
            let in_port = in_ports
                .into_iter()
                .nth(in_idx)
                .ok_or(Push3Error::DeviceNotFound)?;

            let midi_out = MidiOutput::new("libpush3-out")
                .map_err(|e| Push3Error::TransportIo(e.to_string()))?;
            let out_ports = midi_out.ports();
            let out_names: Vec<String> = out_ports
                .iter()
                .map(|p| midi_out.port_name(p).unwrap_or_default())
                .collect();
            let out_idx = pick_push3_live_port_index(&out_names, override_substr)?;
            let out_port = out_ports
                .into_iter()
                .nth(out_idx)
                .ok_or(Push3Error::DeviceNotFound)?;

            let incoming = Arc::new(Mutex::new(Vec::new()));
            let incoming_cb = incoming.clone();
            let in_conn = midi_in
                .connect(
                    &in_port,
                    "libpush3-live-in",
                    move |_stamp, msg, ()| {
                        if let Ok(mut guard) = incoming_cb.lock() {
                            guard.push(msg.to_vec());
                        }
                    },
                    (),
                )
                .map_err(|e| Push3Error::TransportIo(e.to_string()))?;

            let out_conn = midi_out
                .connect(&out_port, "libpush3-live-out")
                .map_err(|e| Push3Error::TransportIo(e.to_string()))?;

            Ok(Self {
                _in_conn: in_conn,
                out_conn,
                incoming,
                port_name: out_names[out_idx].clone(),
            })
        }

        /// Returns the connected OS MIDI port name.
        pub fn port_name(&self) -> &str {
            &self.port_name
        }
    }

    impl MidiTransport for DirectMidi {
        fn send_midi(&mut self, msg: &[u8]) -> Result<(), Push3Error> {
            self.out_conn
                .send(msg)
                .map_err(|e| Push3Error::TransportIo(e.to_string()))
        }

        fn drain_incoming(&mut self, out: &mut Vec<Vec<u8>>) {
            if let Ok(mut guard) = self.incoming.lock() {
                out.append(&mut guard);
            }
        }
    }
}

#[cfg(feature = "direct-usb")]
pub use direct::{DirectMidi, DirectUsbDisplay};
