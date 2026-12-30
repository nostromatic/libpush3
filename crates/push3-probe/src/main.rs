//! Hardware diagnostic & protocol verification CLI for Ableton Push 3 Controller.
//!
//! Subcommands:
//! - `info`: Dump Push 3 USB descriptors (`nusb`) and OS MIDI ports (`midir`).
//! - `display`: Stream 60 fps `960x160` diagnostic test patterns to the Push 3 LCD over native USB.
//! - `midi`: Query Push 3 identity/firmware, optionally enable MPE, and log/save decoded events.
//! - `led-test`: Illuminate a brief RGB rainbow across the 8x8 pad grid.
//! - `clear-leds`: Turn off all button and pad LEDs cleanly.
//! - `ui-demo`: Stream interactive `push3-ui` screens onto the physical Push 3 LCD at 60 fps.

mod lab;
mod midi_io;
mod patterns;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};
use midir::{Ignore, MidiInput, MidiOutput};
use nusb::MaybeFuture;
use nusb::transfer::{Bulk, Out};
use push3_core::constants::{
    ABLETON_VID, DISPLAY_BULK_OUT_ENDPOINT, DISPLAY_INTERFACE_INDEX, PUSH3_PID, RGBA_FRAME_BYTES,
};
use push3_core::sysex::{
    AftertouchMode, device_identity_request, set_aftertouch_mode, set_per_pad_pitch_bend,
};
use push3_core::{
    DisplayWireFrame, EncoderBank, EncoderConfig, LedColor, PadCoord, Push3Button, Push3Encoder,
    Push3Event, Push3Session, SessionConfig, decode_midi_event,
};
use push3_ui::demo::{DemoAppState, DemoPage};
use push3_ui::{Push3Canvas, Theme};
use serde::Serialize;

use crate::midi_io::{clear_all_leds, find_live_midi_in, format_hex, open_live_midi_out};
use crate::patterns::{fill_checkerboard, fill_color_bars, fill_gradient};

#[derive(Debug, Parser)]
#[command(
    name = "push3-probe",
    version,
    about = "Hardware diagnostic & protocol verification tool for Ableton Push 3 Controller"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect connected Push 3 USB descriptors (nusb) and OS MIDI ports (midir).
    Info,

    /// Stream 60 fps 960x160 test patterns to the Push 3 LCD over USB Bulk OUT.
    Display {
        /// Duration in seconds to stream frames.
        #[arg(long, default_value_t = 5)]
        seconds: u64,

        /// Diagnostic pattern to render.
        #[arg(long, value_enum, default_value_t = PatternArg::Bars)]
        pattern: PatternArg,
    },

    /// Listen to Push 3 Live MIDI Port, query firmware identity, and optionally enable MPE.
    Midi {
        /// Duration in seconds to listen for events.
        #[arg(long, default_value_t = 20)]
        seconds: u64,

        /// Send Push 3 MPE + per-pad pitch bend `SysEx` before listening.
        #[arg(long)]
        mpe: bool,

        /// Case-insensitive substring to override MIDI port selection.
        #[arg(long)]
        port_substr: Option<String>,

        /// Optional JSONL output file to save captured events as fixtures.
        #[arg(long)]
        save: Option<PathBuf>,

        /// Also print/record `0xFE` MIDI Active Sensing heartbeat messages (hidden by default).
        #[arg(long)]
        show_active_sensing: bool,
    },

    /// Briefly illuminate an RGB rainbow across all 64 pads to verify Live MIDI OUT control.
    LedTest {
        /// Case-insensitive substring to override MIDI port selection.
        #[arg(long)]
        port_substr: Option<String>,
    },

    /// Turn off all 64 pad LEDs and all button LEDs cleanly.
    ClearLeds {
        /// Case-insensitive substring to override MIDI port selection.
        #[arg(long)]
        port_substr: Option<String>,
    },

    /// Stream interactive `push3-ui` screens onto the physical Push 3 LCD at 60 fps.
    ///
    /// Use Upper Display buttons 1..3 to switch screens, Encoders 1..8 to turn dials,
    /// Jog Wheel to scroll the module browser, and press pads to see live LED feedback.
    UiDemo {
        /// Duration in seconds to run the interactive UI showcase.
        #[arg(long, default_value_t = 20)]
        seconds: u64,
    },

    /// Test B: 5-column 1:1 physical pixel & font sharpness lab on Push 3 LCD.
    Sharpness {
        /// Duration in seconds to hold the sharpness comparison screen.
        #[arg(long, default_value_t = 20)]
        seconds: u64,
    },

    /// Test C: Guided verification of LCD/LED brightness, native Pulse/Blink animations, and custom RGB palette.
    HwVerify,

    /// Test D: Interactive MPE `0x26` cross-pad glide sweep & live X/Y/Z monitor.
    MpeSweep {
        /// Duration in seconds to run the interactive MPE sweep.
        #[arg(long, default_value_t = 25)]
        seconds: u64,

        /// Optional text log file for captured MPE events.
        #[arg(long)]
        save: Option<PathBuf>,
    },

    /// Test E: Monitor USB-C hotplug disconnect/reconnect and Ableton Live `DeviceBusy` detection.
    Hotplug {
        /// Duration in seconds to monitor connection state.
        #[arg(long, default_value_t = 25)]
        seconds: u64,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PatternArg {
    Bars,
    Checker,
    Gradient,
}

#[derive(Debug, Serialize)]
struct CapturedMidiRecord {
    elapsed_ms: u128,
    raw_hex: String,
    bytes: Vec<u8>,
    summary: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Info => run_info(),
        Commands::Display { seconds, pattern } => run_display(seconds, pattern),
        Commands::Midi {
            seconds,
            mpe,
            port_substr,
            save,
            show_active_sensing,
        } => run_midi(
            seconds,
            mpe,
            port_substr.as_deref(),
            save.as_deref(),
            show_active_sensing,
        ),
        Commands::LedTest { port_substr } => run_led_test(port_substr.as_deref()),
        Commands::ClearLeds { port_substr } => {
            let (mut conn, name) = open_live_midi_out("push3-probe-clear", port_substr.as_deref())?;
            clear_all_leds(&mut conn);
            println!("Cleared all button & pad LEDs on: {name}");
            Ok(())
        }
        Commands::UiDemo { seconds } => run_ui_demo(seconds),
        Commands::Sharpness { seconds } => lab::run_sharpness_lab(seconds),
        Commands::HwVerify => lab::run_hw_verify(),
        Commands::MpeSweep { seconds, save } => lab::run_mpe_sweep(seconds, save.as_deref()),
        Commands::Hotplug { seconds } => {
            lab::run_hotplug_probe(seconds);
            Ok(())
        }
    }
}

fn run_info() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== USB Devices matching Ableton VID 0x{ABLETON_VID:04X} ===");
    let devices: Vec<_> = nusb::list_devices()
        .wait()?
        .filter(|d| d.vendor_id() == ABLETON_VID)
        .collect();

    if devices.is_empty() {
        println!("  (No Ableton USB devices found. Is Push 3 powered on in Controller Mode?)");
    } else {
        for dev_info in devices {
            println!(
                "Device: VID=0x{:04X} PID=0x{:04X} Product={:?} Serial={:?}",
                dev_info.vendor_id(),
                dev_info.product_id(),
                dev_info.product_string(),
                dev_info.serial_number()
            );
            for iface in dev_info.interfaces() {
                println!(
                    "  [Interface] num={} class=0x{:02X} sub=0x{:02X} proto=0x{:02X} name={:?}",
                    iface.interface_number(),
                    iface.class(),
                    iface.subclass(),
                    iface.protocol(),
                    iface.interface_string()
                );
            }
            if let Ok(device) = dev_info.open().wait() {
                for cfg in device.configurations() {
                    println!("  Configuration #{}", cfg.configuration_value());
                    for iface in cfg.interfaces() {
                        for alt in iface.alt_settings() {
                            println!(
                                "    Interface {} alt={} class=0x{:02X} sub=0x{:02X} proto=0x{:02X}",
                                alt.interface_number(),
                                alt.alternate_setting(),
                                alt.class(),
                                alt.subclass(),
                                alt.protocol()
                            );
                            for ep in alt.endpoints() {
                                println!(
                                    "      Endpoint addr=0x{:02X} dir={:?} type={:?} max_packet={}",
                                    ep.address(),
                                    ep.direction(),
                                    ep.transfer_type(),
                                    ep.max_packet_size()
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    println!("\n=== MIDI Input Ports (midir) ===");
    let mut midi_in = MidiInput::new("push3-probe-info-in")?;
    midi_in.ignore(Ignore::None);
    for (idx, port) in midi_in.ports().iter().enumerate() {
        println!("  IN  [{idx}]: {}", midi_in.port_name(port)?);
    }

    println!("\n=== MIDI Output Ports (midir) ===");
    let midi_out = MidiOutput::new("push3-probe-info-out")?;
    for (idx, port) in midi_out.ports().iter().enumerate() {
        println!("  OUT [{idx}]: {}", midi_out.port_name(port)?);
    }

    Ok(())
}

fn run_display(seconds: u64, pattern: PatternArg) -> Result<(), Box<dyn std::error::Error>> {
    let dev_info = nusb::list_devices()
        .wait()?
        .find(|d| d.vendor_id() == ABLETON_VID && d.product_id() == PUSH3_PID)
        .ok_or("Push 3 Controller (VID 0x2982, PID 0x1969) not found")?;

    println!(
        "Opening Push 3 Display (interface={DISPLAY_INTERFACE_INDEX}, ep=0x{DISPLAY_BULK_OUT_ENDPOINT:02X})..."
    );
    let device = dev_info.open().wait()?;
    let interface = device.claim_interface(DISPLAY_INTERFACE_INDEX).wait()?;
    let mut writer = interface
        .endpoint::<Bulk, Out>(DISPLAY_BULK_OUT_ENDPOINT)?
        .writer(16384);

    // Pre-allocate both RGBA canvas and wire buffer once (zero per-frame allocations).
    let mut rgba = vec![0u8; RGBA_FRAME_BYTES];
    let mut wire = DisplayWireFrame::new();
    let start = Instant::now();
    let duration = Duration::from_secs(seconds);
    let frame_period = Duration::from_micros(16_667); // ~60 fps
    let mut frame_count: u64 = 0;

    println!("Streaming {pattern:?} pattern for {seconds}s...");
    while start.elapsed() < duration {
        let frame_start = Instant::now();
        let phase = (frame_count as usize).wrapping_mul(8);
        match pattern {
            PatternArg::Bars => fill_color_bars(&mut rgba, phase),
            PatternArg::Checker => fill_checkerboard(&mut rgba, phase / 2),
            PatternArg::Gradient => fill_gradient(&mut rgba, phase),
        }

        wire.encode_rgba(&rgba)?;
        // Discrete 16-byte USB bulk short packet sync header, followed by 327,680-byte payload.
        writer.write_all(wire.header())?;
        writer.flush()?;
        writer.write_all(wire.payload())?;
        writer.flush()?;

        frame_count += 1;
        if let Some(remaining) = frame_period.checked_sub(frame_start.elapsed()) {
            thread::sleep(remaining);
        }
    }

    let total_secs = start.elapsed().as_secs_f64();
    #[allow(clippy::cast_precision_loss)]
    let avg_fps = (frame_count as f64) / total_secs.max(0.001);
    println!("Done! Sent {frame_count} frames in {total_secs:.2}s ({avg_fps:.1} fps).");
    Ok(())
}

fn run_midi(
    seconds: u64,
    enable_mpe: bool,
    port_substr: Option<&str>,
    save_path: Option<&Path>,
    show_active_sensing: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (midi_in, in_port, in_name) = find_live_midi_in("push3-probe-in", port_substr)?;
    let (mut out_conn, out_name) = open_live_midi_out("push3-probe-out", port_substr)?;

    println!("MIDI IN : {in_name}");
    println!("MIDI OUT: {out_name}");

    let writer: Option<Arc<Mutex<BufWriter<File>>>> = match save_path {
        Some(path) => {
            println!("Saving captured events to {}", path.display());
            Some(Arc::new(Mutex::new(BufWriter::new(File::create(path)?))))
        }
        None => None,
    };

    let start = Instant::now();
    let writer_cb = writer.clone();
    let _in_conn = midi_in.connect(
        &in_port,
        "push3-probe-listen",
        move |_stamp_us, msg, ()| {
            if !show_active_sensing && msg == [0xFE] {
                return;
            }
            let elapsed_ms = start.elapsed().as_millis();
            let raw_hex = format_hex(msg);
            let summary = match decode_midi_event(msg) {
                Some(ev) => ev.to_string(),
                None => format!("Unmapped (len={})", msg.len()),
            };
            println!("[{elapsed_ms:6} ms] {summary:<52} | {raw_hex}");

            if let Some(ref w) = writer_cb
                && let Ok(mut guard) = w.lock()
            {
                let rec = CapturedMidiRecord {
                    elapsed_ms,
                    raw_hex,
                    bytes: msg.to_vec(),
                    summary,
                };
                if let Ok(line) = serde_json::to_string(&rec) {
                    let _ = writeln!(guard, "{line}");
                }
            }
        },
        (),
    )?;

    out_conn.send(&device_identity_request())?;
    if enable_mpe {
        out_conn.send(&set_aftertouch_mode(AftertouchMode::Mpe))?;
        out_conn.send(&set_per_pad_pitch_bend(true))?;
        println!("MPE enabled (0x1E 02 + per-pad pitch bend).");
    }

    println!("Listening for {seconds}s...");
    thread::sleep(Duration::from_secs(seconds));

    if let Some(w) = writer
        && let Ok(mut guard) = w.lock()
    {
        let _ = guard.flush();
    }
    println!("MIDI capture complete.");
    Ok(())
}

fn run_led_test(port_substr: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    const PALETTE: [u8; 8] = [127, 3, 9, 13, 21, 33, 45, 57];

    let (mut out_conn, out_name) = open_live_midi_out("push3-probe-led", port_substr)?;
    println!("Lighting 8x8 pad rainbow on: {out_name}");

    for row in 0..8u8 {
        for col in 0..8u8 {
            if let Some(pad) = PadCoord::new(row, col) {
                let color = PALETTE[((row + col) % 8) as usize];
                out_conn.send(&[0x90, pad.to_note(), color])?;
            }
        }
    }

    println!("Holding rainbow for 3 seconds...");
    thread::sleep(Duration::from_secs(3));
    clear_all_leds(&mut out_conn);
    println!("LED test complete (all LEDs cleared).");
    Ok(())
}

fn sync_ui_demo_leds(
    session: &mut Push3Session,
    page: DemoPage,
    accel_on: bool,
    fine_active: bool,
) {
    let active_idx = match page {
        DemoPage::ParameterBank => 0,
        DemoPage::ModuleBrowser => 1,
        DemoPage::SequencerScope => 2,
    };
    for i in 0..3u8 {
        let color = if i == active_idx {
            LedColor::WHITE
        } else {
            LedColor::DIM_WHITE
        };
        session
            .leds_mut()
            .set_button(Push3Button::UpperDisplay(i), color);
    }
    session
        .leds_mut()
        .set_button(Push3Button::LowerDisplay(0), LedColor::WHITE);
    session.leds_mut().set_button(
        Push3Button::LowerDisplay(1),
        if accel_on {
            LedColor::WHITE
        } else {
            LedColor::DIM_WHITE
        },
    );
    session.leds_mut().set_button(
        Push3Button::LowerDisplay(2),
        if fine_active {
            LedColor::CYAN
        } else {
            LedColor::DIM_WHITE
        },
    );
}

#[allow(clippy::too_many_lines)]
fn run_ui_demo(seconds: u64) -> Result<(), Box<dyn std::error::Error>> {
    const DIAL_NAMES: [&str; 8] = [
        "Cutoff",
        "Resonance",
        "FM Index",
        "Morph",
        "Decay",
        "Drive",
        "Reverb",
        "Master",
    ];

    println!("Opening Push 3 interactive UI showcase (`Push3Session::open_direct`)...");
    let mut session = Push3Session::open_direct(SessionConfig::default())?;
    let mut canvas = Push3Canvas::new();
    let theme = Theme::default();
    let defaults = DemoAppState::default();
    let mut state = DemoAppState {
        dial_touched: [false; 8],
        footer_slot0_label: Some("Res: MED".to_string()),
        footer_slot1_label: Some("Accel ON".to_string()),
        footer_slot1_active: true,
        ..defaults.clone()
    };
    let mut encoders = EncoderBank::new(EncoderConfig::default());
    let mut shift_held = false;
    let mut fine_latched = false;
    let mut delete_held = false;
    let mut toast_until: Option<Instant> = None;
    let mut events = Vec::with_capacity(64);

    sync_ui_demo_leds(&mut session, state.page, true, false);
    session.flush_leds()?;

    println!("Running interactive `push3-ui` demo for {seconds}s:");
    println!("  - Upper Display 1..3 : switch pages (PARAMS / PATCH / SEQ)");
    println!("  - Lower Display 1    : cycle encoder resolution (COARSE / MED / FINE)");
    println!("  - Lower Display 2    : toggle velocity acceleration (Accel ON / Linear)");
    println!("  - Shift / Lower 3    : 10x Fine precision mode");
    println!("  - Delete + Touch Enc : reset dial to default value");
    println!("  - Encoders 1..8      : capacitive touch highlights card, turn adjusts dial");
    println!("  - Jog Wheel          : scroll Patch Module Browser");
    println!("  - Any Pad            : lights up cyan while held");

    let start = Instant::now();
    let duration = Duration::from_secs(seconds);
    let mut last_tick = Instant::now();
    let mut step_accum = 0.0f32;

    while start.elapsed() < duration {
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32().min(0.1);
        last_tick = now;

        state.scope_phase = (state.scope_phase + dt * 5.0) % std::f32::consts::TAU;
        step_accum += dt;
        if step_accum >= 0.25 {
            step_accum -= 0.25;
            state.playhead = (state.playhead + 1) % 16;
        }
        if let Some(deadline) = toast_until
            && now >= deadline
        {
            state.toast = None;
            toast_until = None;
        }

        events.clear();
        session.drain_events(&mut events);
        for ev in &events {
            match *ev {
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(0),
                    pressed: true,
                } => {
                    state.page = DemoPage::ParameterBank;
                    sync_ui_demo_leds(
                        &mut session,
                        state.page,
                        encoders.config().acceleration > 0.0,
                        state.fine_active,
                    );
                }
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(1),
                    pressed: true,
                } => {
                    state.page = DemoPage::ModuleBrowser;
                    sync_ui_demo_leds(
                        &mut session,
                        state.page,
                        encoders.config().acceleration > 0.0,
                        state.fine_active,
                    );
                }
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(2),
                    pressed: true,
                } => {
                    state.page = DemoPage::SequencerScope;
                    sync_ui_demo_leds(
                        &mut session,
                        state.page,
                        encoders.config().acceleration > 0.0,
                        state.fine_active,
                    );
                }
                Push3Event::Button {
                    button: Push3Button::LowerDisplay(0),
                    pressed: true,
                } => {
                    let next = encoders.config().sensitivity.next_preset();
                    encoders.config_mut().sensitivity = next;
                    state.footer_slot0_label = Some(format!("Res: {}", next.short_label()));
                    state.toast = Some((
                        format!("ENCODER: {}", next.short_label()),
                        format!("{:.0} DETENTS / FULL SWEEP", next.steps_per_sweep()),
                    ));
                    toast_until = Some(now + Duration::from_millis(1200));
                }
                Push3Event::Button {
                    button: Push3Button::LowerDisplay(1),
                    pressed: true,
                } => {
                    let next_accel = if encoders.config().acceleration > 0.0 {
                        0.0
                    } else {
                        0.35
                    };
                    encoders.config_mut().acceleration = next_accel;
                    let on = next_accel > 0.0;
                    state.footer_slot1_label =
                        Some(if on { "Accel ON" } else { "Linear" }.to_string());
                    state.footer_slot1_active = on;
                    sync_ui_demo_leds(&mut session, state.page, on, state.fine_active);
                    state.toast = Some((
                        if on { "ACCELERATION ON" } else { "LINEAR MODE" }.to_string(),
                        if on {
                            "FAST SPINS SWEEP QUICKER"
                        } else {
                            "STRICT 1:1 DETENT STEPPING"
                        }
                        .to_string(),
                    ));
                    toast_until = Some(now + Duration::from_millis(1200));
                }
                Push3Event::Button {
                    button: Push3Button::LowerDisplay(2),
                    pressed: true,
                } => {
                    fine_latched = !fine_latched;
                    state.fine_active = shift_held || fine_latched;
                    sync_ui_demo_leds(
                        &mut session,
                        state.page,
                        encoders.config().acceleration > 0.0,
                        state.fine_active,
                    );
                }
                Push3Event::Button {
                    button: Push3Button::Shift,
                    pressed,
                } => {
                    shift_held = pressed;
                    state.fine_active = shift_held || fine_latched;
                    sync_ui_demo_leds(
                        &mut session,
                        state.page,
                        encoders.config().acceleration > 0.0,
                        state.fine_active,
                    );
                }
                Push3Event::Button {
                    button: Push3Button::Delete,
                    pressed,
                } => {
                    delete_held = pressed;
                    if pressed {
                        // Also reset any encoder currently being touched
                        for slot in 0..8 {
                            if state.dial_touched[slot] {
                                state.dial_values[slot] = defaults.dial_values[slot];
                                state.toast = Some((
                                    format!("RESET: {}", DIAL_NAMES[slot]),
                                    "RESTORED DEFAULT VALUE".to_string(),
                                ));
                                toast_until = Some(now + Duration::from_millis(1000));
                            }
                        }
                    }
                }
                Push3Event::EncoderTouch {
                    encoder: Push3Encoder::Main(idx),
                    touched,
                } if usize::from(idx) < 8 => {
                    let slot = usize::from(idx);
                    state.dial_touched[slot] = touched;
                    if touched && delete_held {
                        state.dial_values[slot] = defaults.dial_values[slot];
                        state.toast = Some((
                            format!("RESET: {}", DIAL_NAMES[slot]),
                            "RESTORED DEFAULT VALUE".to_string(),
                        ));
                        toast_until = Some(now + Duration::from_millis(1000));
                    }
                }
                Push3Event::EncoderTurn {
                    encoder: enc @ Push3Encoder::Main(idx),
                    delta,
                } if usize::from(idx) < 8 => {
                    let slot = usize::from(idx);
                    state.dial_values[slot] = encoders.apply_continuous(
                        enc,
                        state.dial_values[slot],
                        delta,
                        state.fine_active,
                    );
                }
                Push3Event::JogWheelRotate { delta } => {
                    if delta > 0 {
                        state.browser_selected = (state.browser_selected + 1).min(5);
                    } else if delta < 0 {
                        state.browser_selected = state.browser_selected.saturating_sub(1);
                    }
                }
                Push3Event::PadPress { pad, .. } => {
                    session.leds_mut().set_pad(pad, LedColor::CYAN);
                }
                Push3Event::PadRelease { pad, .. } => {
                    session.leds_mut().set_pad(pad, LedColor::OFF);
                }
                _ => {}
            }
        }

        state.render(&mut canvas, &theme);
        session.submit_rgba(canvas.rgba_bytes())?;
        let _ = session.flush_leds();
        thread::sleep(Duration::from_millis(16));
    }

    session.leds_mut().clear_all();
    let _ = session.flush_leds();
    println!(
        "UI demo complete! Streamed {} frames over Push3Session.",
        session.frames_sent()
    );
    Ok(())
}
