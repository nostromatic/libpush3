//! High-level threaded [`Push3Session`] managing 60 fps display pacing, keepalive,
//! LED dirty-diff flushing, and non-blocking event polling (`REQ-LIB-004`, `REQ-LIB-012`, `REQ-LIB-013`).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::constants::RGBA_FRAME_BYTES;
use crate::controls::{Push3Event, decode_midi_event};
use crate::display::DisplayWireFrame;
use crate::error::Push3Error;
use crate::led::{
    LedSurface, Rgb8, reapply_palette_sysex, set_led_brightness_sysex, set_palette_entry_sysex,
};
use crate::mpe::MpeTracker;
use crate::sysex::{
    AftertouchMode, MidiMode, set_aftertouch_mode, set_display_brightness, set_midi_mode,
    set_per_pad_pitch_bend,
};
use crate::transport::{ConnectionState, DisplayTransport, MidiTransport};

/// Configuration for [`Push3Session`].
#[derive(Debug, Clone, Copy)]
pub struct SessionConfig {
    /// Maximum display frame rate (default: `60` fps).
    pub target_fps: u32,
    /// Idle keepalive re-send interval so Push 3's ~2 s hardware watchdog never blanks the LCD.
    pub keepalive_interval: Duration,
    /// Initial pad pressure / expression mode (`AftertouchMode::Mpe` by default).
    pub aftertouch_mode: AftertouchMode,
    /// Enable Push 3 per-pad horizontal pitch bend when in MPE mode (`true` by default).
    pub per_pad_pitch_bend: bool,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            target_fps: 60,
            keepalive_interval: Duration::from_millis(800),
            aftertouch_mode: AftertouchMode::Mpe,
            per_pad_pitch_bend: true,
        }
    }
}

struct DisplaySlot {
    rgba: Vec<u8>,
    generation: u64,
}

/// High-level Push 3 Controller session running display streaming on a dedicated background thread
/// so audio/UI callers never block on USB I/O.
pub struct Push3Session {
    midi: Box<dyn MidiTransport>,
    leds: LedSurface,
    mpe: MpeTracker,
    raw_midi_scratch: Vec<Vec<u8>>,
    led_midi_scratch: Vec<[u8; 3]>,
    display_slot: Arc<Mutex<DisplaySlot>>,
    display_stop: Arc<AtomicBool>,
    display_healthy: Arc<AtomicBool>,
    display_frames_sent: Arc<AtomicU64>,
    display_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Push3Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Push3Session")
            .field("state", &self.connection_state())
            .field("frames_sent", &self.frames_sent())
            .finish_non_exhaustive()
    }
}

impl Push3Session {
    /// Starts a [`Push3Session`] on top of any [`DisplayTransport`] + [`MidiTransport`] pair
    /// (works identically with [`crate::DirectUsbDisplay`]+[`crate::DirectMidi`] or [`crate::SimulatorDisplay`]+[`crate::SimulatorMidi`]).
    ///
    /// # Errors
    /// Returns [`Push3Error`] if initial Live Mode / MPE `SysEx` handshake fails.
    pub fn start(
        mut display: Box<dyn DisplayTransport>,
        mut midi: Box<dyn MidiTransport>,
        config: SessionConfig,
    ) -> Result<Self, Push3Error> {
        // Initialize Push 3 into Live Mode + requested expression mode.
        midi.send_midi(&set_midi_mode(MidiMode::Live))?;
        midi.send_midi(&set_aftertouch_mode(config.aftertouch_mode))?;
        midi.send_midi(&set_per_pad_pitch_bend(
            config.aftertouch_mode == AftertouchMode::Mpe && config.per_pad_pitch_bend,
        ))?;

        let display_slot = Arc::new(Mutex::new(DisplaySlot {
            rgba: vec![0u8; RGBA_FRAME_BYTES],
            generation: 0,
        }));
        let display_stop = Arc::new(AtomicBool::new(false));
        let display_healthy = Arc::new(AtomicBool::new(true));
        let display_frames_sent = Arc::new(AtomicU64::new(0));

        let slot_bg = display_slot.clone();
        let stop_bg = display_stop.clone();
        let healthy_bg = display_healthy.clone();
        let sent_bg = display_frames_sent.clone();
        let frame_period = Duration::from_micros(1_000_000 / u64::from(config.target_fps.max(1)));
        let keepalive = config.keepalive_interval;

        let handle = thread::Builder::new()
            .name("push3-display".to_string())
            .spawn(move || {
                let mut local_rgba = vec![0u8; RGBA_FRAME_BYTES];
                let mut wire = DisplayWireFrame::new();
                let mut last_gen = u64::MAX;
                let mut last_send = Instant::now()
                    .checked_sub(keepalive)
                    .unwrap_or_else(Instant::now);

                while !stop_bg.load(Ordering::Relaxed) {
                    let tick_start = Instant::now();
                    let mut dirty = false;

                    if let Ok(guard) = slot_bg.lock()
                        && guard.generation != last_gen
                    {
                        local_rgba.copy_from_slice(&guard.rgba);
                        last_gen = guard.generation;
                        dirty = true;
                    }

                    let need_keepalive = last_send.elapsed() >= keepalive;
                    if dirty || need_keepalive {
                        if dirty {
                            let _ = wire.encode_rgba(&local_rgba);
                        }
                        match display.send_frame(&wire) {
                            Ok(()) => {
                                healthy_bg.store(true, Ordering::Relaxed);
                                sent_bg.fetch_add(1, Ordering::Relaxed);
                                last_send = Instant::now();
                            }
                            Err(_) => {
                                healthy_bg.store(false, Ordering::Relaxed);
                            }
                        }
                    }

                    if let Some(remaining) = frame_period.checked_sub(tick_start.elapsed()) {
                        thread::sleep(remaining);
                    }
                }
            })
            .map_err(|e| Push3Error::TransportIo(e.to_string()))?;

        let mut leds = LedSurface::new();
        leds.mark_all_dirty();

        Ok(Self {
            midi,
            leds,
            mpe: MpeTracker::new(),
            raw_midi_scratch: Vec::with_capacity(64),
            led_midi_scratch: Vec::with_capacity(135),
            display_slot,
            display_stop,
            display_healthy,
            display_frames_sent,
            display_thread: Some(handle),
        })
    }

    /// Opens a direct hardware session against a connected Ableton Push 3 Controller
    /// (`nusb` native USB display + `midir` Live Port).
    ///
    /// # Errors
    /// Returns [`Push3Error::DeviceNotFound`], [`Push3Error::DeviceBusy`], or [`Push3Error::TransportIo`].
    #[cfg(feature = "direct-usb")]
    pub fn open_direct(config: SessionConfig) -> Result<Self, Push3Error> {
        let display = crate::transport::DirectUsbDisplay::open()?;
        let midi = crate::transport::DirectMidi::open(None)?;
        Self::start(Box::new(display), Box::new(midi), config)
    }

    /// Submits a `960x160` `RGBA8888` framebuffer (`614,400` bytes) to the background 60 fps
    /// display thread without blocking on USB I/O (`REQ-LIB-013`).
    ///
    /// # Errors
    /// Returns [`Push3Error::InvalidRgbaBufferLength`] if `rgba.len() != 614_400`.
    pub fn submit_rgba(&self, rgba: &[u8]) -> Result<(), Push3Error> {
        if rgba.len() != RGBA_FRAME_BYTES {
            return Err(Push3Error::InvalidRgbaBufferLength {
                expected: RGBA_FRAME_BYTES,
                actual: rgba.len(),
            });
        }
        if let Ok(mut guard) = self.display_slot.lock() {
            guard.rgba.copy_from_slice(rgba);
            guard.generation = guard.generation.wrapping_add(1);
        }
        Ok(())
    }

    /// Drains all pending decoded [`Push3Event`]s into `out` and updates the internal [`MpeTracker`].
    pub fn drain_events(&mut self, out: &mut Vec<Push3Event>) -> usize {
        self.raw_midi_scratch.clear();
        self.midi.drain_incoming(&mut self.raw_midi_scratch);
        let start_len = out.len();
        for pkt in &self.raw_midi_scratch {
            if let Some(ev) = decode_midi_event(pkt) {
                self.mpe.handle_event(&ev);
                out.push(ev);
            }
        }
        out.len() - start_len
    }

    /// Mutable access to the LED shadow buffer (call [`Self::flush_leds`] to push dirty diffs).
    pub fn leds_mut(&mut self) -> &mut LedSurface {
        &mut self.leds
    }

    /// Read-only access to the live multi-voice [`MpeTracker`].
    pub fn mpe(&self) -> &MpeTracker {
        &self.mpe
    }

    /// Flushes only changed pad/button LEDs over MIDI (`REQ-LIB-022`), returning the number of packets sent.
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn flush_leds(&mut self) -> Result<usize, Push3Error> {
        self.led_midi_scratch.clear();
        let count = self.leds.drain_dirty_midi(&mut self.led_midi_scratch);
        for pkt in &self.led_midi_scratch {
            self.midi.send_midi(pkt)?;
        }
        Ok(count)
    }

    /// Switches Push 3 pad expression mode at runtime (`REQ-LIB-021`).
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn set_aftertouch_mode(
        &mut self,
        mode: AftertouchMode,
        per_pad_pitch_bend: bool,
    ) -> Result<(), Push3Error> {
        self.mpe.reset();
        self.midi.send_midi(&set_aftertouch_mode(mode))?;
        self.midi.send_midi(&set_per_pad_pitch_bend(
            mode == AftertouchMode::Mpe && per_pad_pitch_bend,
        ))
    }

    /// Sets Push 3 LCD backlight brightness (`0..=255`, `REQ-LIB-014`).
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn set_display_brightness(&mut self, brightness: u8) -> Result<(), Push3Error> {
        self.midi.send_midi(&set_display_brightness(brightness))
    }

    /// Sets Push 3 LED brightness (`0..=127`).
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn set_led_brightness(&mut self, brightness: u8) -> Result<(), Push3Error> {
        self.midi.send_midi(&set_led_brightness_sysex(brightness))
    }

    /// Programs a custom 24-bit RGB color into Push 3's hardware LED palette (`0..=127`, `SysEx 0x03`).
    /// Call [`Self::reapply_palette`] after updating entries to make changes visible immediately.
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn set_palette_entry(
        &mut self,
        entry_index: u8,
        rgb: Rgb8,
        white: u8,
    ) -> Result<(), Push3Error> {
        self.midi
            .send_midi(&set_palette_entry_sysex(entry_index, rgb, white))
    }

    /// Applies previously uploaded custom LED palette entries immediately (`SysEx 0x05`).
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn reapply_palette(&mut self) -> Result<(), Push3Error> {
        self.midi.send_midi(&reapply_palette_sysex())
    }

    /// Sends a raw MIDI or `SysEx` message on Push 3's Live MIDI OUT port (e.g., MIDI Clock `0xF8`
    /// or experimental `SysEx` probes).
    ///
    /// # Errors
    /// Returns [`Push3Error::TransportIo`] if MIDI output fails.
    pub fn send_raw_midi(&mut self, msg: &[u8]) -> Result<(), Push3Error> {
        self.midi.send_midi(msg)
    }

    /// Returns the current display transport connection state.
    pub fn connection_state(&self) -> ConnectionState {
        if self.display_healthy.load(Ordering::Relaxed) {
            ConnectionState::Connected
        } else {
            ConnectionState::Disconnected
        }
    }

    /// Returns total display frames transmitted since session start.
    pub fn frames_sent(&self) -> u64 {
        self.display_frames_sent.load(Ordering::Relaxed)
    }
}

impl Drop for Push3Session {
    fn drop(&mut self) {
        self.display_stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.display_thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{PadCoord, Push3Button};
    use crate::led::LedColor;
    use crate::transport::SimulatorHandle;

    #[test]
    fn simulator_session_streams_display_keepalive_leds_and_events() {
        let (sim, display, midi) = SimulatorHandle::new_pair();
        let config = SessionConfig {
            target_fps: 60,
            keepalive_interval: Duration::from_millis(40),
            ..SessionConfig::default()
        };
        let mut session = Push3Session::start(Box::new(display), Box::new(midi), config).unwrap();

        // Submit a pure-red RGBA frame and verify simulator receives & unpacks it via wire codec
        let mut red_rgba = vec![0u8; RGBA_FRAME_BYTES];
        for px in red_rgba.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[255, 0, 0, 255]);
        }
        session.submit_rgba(&red_rgba).unwrap();
        thread::sleep(Duration::from_millis(120));

        assert!(
            session.frames_sent() >= 2,
            "expected initial + keepalive frames"
        );
        let lcd = sim.snapshot_lcd_rgba();
        assert_eq!(&lcd[0..4], &[248, 0, 0, 255]); // 5-bit Red quantized (31 << 3 = 248)

        // Test LED dirty-diff flush into simulator
        let pad = PadCoord::new(2, 3).unwrap();
        session.leds_mut().set_pad(pad, LedColor::CYAN);
        session
            .leds_mut()
            .set_button(Push3Button::Play, LedColor::WHITE);
        let flushed = session.flush_leds().unwrap();
        assert!(flushed >= 2);
        assert_eq!(sim.pad_led(pad), LedColor::CYAN);
        assert_eq!(sim.button_led(Push3Button::Play), LedColor::WHITE);

        // Inject synthetic button + pad events and drain via session
        sim.inject_button(Push3Button::Play, true);
        sim.inject_pad(pad, 110);
        let mut events = Vec::new();
        assert_eq!(session.drain_events(&mut events), 2);
        assert_eq!(
            events[0],
            Push3Event::Button {
                button: Push3Button::Play,
                pressed: true,
            }
        );

        // Simulate display fault and verify health transitions to Disconnected
        sim.set_display_error(Some(Push3Error::DeviceBusy));
        thread::sleep(Duration::from_millis(80));
        assert_eq!(session.connection_state(), ConnectionState::Disconnected);
    }
}
