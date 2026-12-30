//! Hardware diagnostic & protocol verification CLI for Ableton Push 3 Controller.
//!
//! Subcommands:
//! - `info`: Dump Push 3 USB descriptors (`nusb`) and OS MIDI ports (`midir`).
//! - `display`: Stream 60 fps `960x160` diagnostic test patterns to the Push 3 LCD over native USB.
//! - `midi`: Query Push 3 identity/firmware, optionally enable MPE, and log/save decoded events.
//! - `led-test`: Illuminate a brief RGB rainbow across the 8x8 pad grid.
//! - `clear-leds`: Turn off all button and pad LEDs cleanly.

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
use push3_core::{DisplayWireFrame, PadCoord, decode_midi_event};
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
