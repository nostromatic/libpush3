//! M0 Hardware Verification & Reverse-Engineering CLI for Ableton Push 3 Controller.
//!
//! Subcommands:
//! - `info`: Dump Push 3 USB descriptors (`nusb`) and OS MIDI ports (`midir`).
//! - `display`: Stream 60 fps `960x160` diagnostic test patterns to the Push 3 LCD over `WinUSB`.
//! - `midi`: Query Push 3 identity/firmware, optionally enable MPE, and log/save raw MIDI/`SysEx` events.
//! - `led-test`: Light a brief RGB rainbow across the 8x8 pad grid over Live MIDI OUT.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};
use midir::{Ignore, MidiInput, MidiOutput};
use nusb::MaybeFuture;
use nusb::transfer::{Bulk, Out};
use push3_core::constants::{
    ABLETON_VID, DISPLAY_BULK_OUT_ENDPOINT, DISPLAY_INTERFACE_INDEX, PUSH3_PID,
};
use push3_core::display::{
    DisplayWireFrame, FrameHeaderVariant, PixelOrder, generate_checkerboard_rgba,
    generate_color_bars_rgba, generate_gradient_rgba,
};
use push3_core::midi::{coords_to_pad_note, format_hex, format_midi_summary};
use push3_core::sysex::{
    AftertouchMode, MidiMode, device_identity_request, set_aftertouch_mode, set_midi_mode,
    set_per_pad_pitch_bend,
};
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(
    name = "push3-probe",
    version,
    about = "M0 hardware probe & protocol verification tool for Ableton Push 3 Controller"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect connected Push 3 USB descriptors (nusb) and MIDI ports (midir).
    Info,

    /// Stream 60 fps 960x160 test patterns to the Push 3 LCD display over USB Bulk OUT.
    Display {
        /// Duration in seconds to stream frames.
        #[arg(long, default_value_t = 5)]
        seconds: u64,

        /// Diagnostic pattern to render.
        #[arg(long, value_enum, default_value_t = PatternArg::Bars)]
        pattern: PatternArg,

        /// 16-byte frame header variant (`ffcc` = FF CC AA 88, `efcd` = EF CD AB 89).
        #[arg(long, value_enum, default_value_t = HeaderArg::Ffcc)]
        header: HeaderArg,

        /// 16-bit pixel channel layout (`bgr565` default, `rgb565` diagnostic).
        #[arg(long, value_enum, default_value_t = PixelOrderArg::Bgr565)]
        pixel_order: PixelOrderArg,

        /// Override USB interface index (default: 0).
        #[arg(long, default_value_t = DISPLAY_INTERFACE_INDEX)]
        interface: u8,

        /// Override Bulk OUT endpoint address in hex or decimal (default: 0x01).
        #[arg(long, default_value_t = DISPLAY_BULK_OUT_ENDPOINT)]
        endpoint: u8,
    },

    /// Listen to Push 3 Live MIDI Port, query device identity, and optionally enable MPE.
    Midi {
        /// Duration in seconds to listen for events.
        #[arg(long, default_value_t = 20)]
        seconds: u64,

        /// Send Push 3 MPE + per-pad pitch bend `SysEx` before listening.
        #[arg(long)]
        mpe: bool,

        /// Case-insensitive substring to select MIDI port (defaults to Push 3 Live Port).
        #[arg(long)]
        port_substr: Option<String>,

        /// Optional JSONL output file to save captured events as M0 protocol fixtures.
        #[arg(long)]
        save: Option<PathBuf>,

        /// Also print/record `0xFE` MIDI Active Sensing heartbeat messages (hidden by default).
        #[arg(long)]
        show_active_sensing: bool,
    },

    /// Briefly illuminate an RGB rainbow across all 64 pads to verify Live MIDI OUT control.
    LedTest {
        /// Case-insensitive substring to select MIDI port.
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

#[derive(Debug, Clone, Copy, ValueEnum)]
enum HeaderArg {
    Ffcc,
    Efcd,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PixelOrderArg {
    Bgr565,
    Rgb565,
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
        Commands::Display {
            seconds,
            pattern,
            header,
            pixel_order,
            interface,
            endpoint,
        } => run_display(seconds, pattern, header, pixel_order, interface, endpoint),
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
                "Device: VID=0x{:04X} PID=0x{:04X} Manufacturer={:?} Product={:?} Serial={:?}",
                dev_info.vendor_id(),
                dev_info.product_id(),
                dev_info.manufacturer_string(),
                dev_info.product_string(),
                dev_info.serial_number()
            );

            for iface in dev_info.interfaces() {
                println!(
                    "  [DeviceInfo Interface] num={} class=0x{:02X} sub=0x{:02X} proto=0x{:02X} name={:?}",
                    iface.interface_number(),
                    iface.class(),
                    iface.subclass(),
                    iface.protocol(),
                    iface.interface_string()
                );
            }

            match dev_info.open().wait() {
                Ok(device) => {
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
                Err(err) => {
                    println!("  Could not open USB device descriptors: {err}");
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

fn run_display(
    seconds: u64,
    pattern: PatternArg,
    header_arg: HeaderArg,
    pixel_order_arg: PixelOrderArg,
    interface_num: u8,
    endpoint_addr: u8,
) -> Result<(), Box<dyn std::error::Error>> {
    let header = match header_arg {
        HeaderArg::Ffcc => FrameHeaderVariant::Ffcc,
        HeaderArg::Efcd => FrameHeaderVariant::Efcd,
    };
    let pixel_order = match pixel_order_arg {
        PixelOrderArg::Bgr565 => PixelOrder::Bgr565,
        PixelOrderArg::Rgb565 => PixelOrder::Rgb565,
    };

    let dev_info = nusb::list_devices()
        .wait()?
        .find(|d| d.vendor_id() == ABLETON_VID && d.product_id() == PUSH3_PID)
        .ok_or("Push 3 Controller (VID 0x2982, PID 0x1969) not found")?;

    println!(
        "Opening Push 3 Display (interface={interface_num}, ep=0x{endpoint_addr:02X}, header={header:?}, order={pixel_order:?})..."
    );
    let device = dev_info.open().wait()?;
    let interface = device.claim_interface(interface_num).wait()?;
    let mut writer = interface
        .endpoint::<Bulk, Out>(endpoint_addr)?
        .writer(16384);

    let mut wire = DisplayWireFrame::new();
    let start = Instant::now();
    let duration = Duration::from_secs(seconds);
    let frame_period = Duration::from_micros(16_667); // ~60 fps
    let mut frame_count: u64 = 0;

    println!("Streaming {pattern:?} pattern for {seconds}s...");
    while start.elapsed() < duration {
        let frame_start = Instant::now();
        let phase = (frame_count as usize).wrapping_mul(8);
        let rgba = match pattern {
            PatternArg::Bars => generate_color_bars_rgba(phase),
            PatternArg::Checker => generate_checkerboard_rgba(phase / 2),
            PatternArg::Gradient => generate_gradient_rgba(phase),
        };

        wire.encode_rgba(&rgba, pixel_order)?;
        // CRITICAL: Push 2/3 display hardware requires the 16-byte frame header to arrive
        // as its own discrete 16-byte USB bulk transfer (short packet), separate from the
        // 327,680-byte pixel payload transfers.
        writer.write_all(header.bytes())?;
        writer.flush()?;
        writer.write_all(wire.payload())?;
        writer.flush()?;

        frame_count += 1;
        let elapsed = frame_start.elapsed();
        if let Some(remaining) = frame_period.checked_sub(elapsed) {
            thread::sleep(remaining);
        }
    }

    let total_secs = start.elapsed().as_secs_f64();
    #[allow(clippy::cast_precision_loss)]
    let avg_fps = (frame_count as f64) / total_secs.max(0.001);
    println!("Done! Sent {frame_count} frames in {total_secs:.2}s ({avg_fps:.1} fps).");
    Ok(())
}

fn select_push3_live_port<T>(
    ports: &[T],
    name_fn: impl Fn(&T) -> Result<String, midir::PortInfoError>,
    override_substr: Option<&str>,
) -> Result<(usize, String), Box<dyn std::error::Error>> {
    let mut candidates = Vec::new();
    for (idx, p) in ports.iter().enumerate() {
        let name = name_fn(p)?;
        candidates.push((idx, name));
    }

    if let Some(sub) = override_substr {
        let sub_lower = sub.to_ascii_lowercase();
        if let Some((idx, name)) = candidates
            .iter()
            .find(|(_, n)| n.to_ascii_lowercase().contains(&sub_lower))
        {
            return Ok((*idx, name.clone()));
        }
        return Err(format!("No MIDI port matching '{sub}'").into());
    }

    // Prefer "Ableton Push 3" Live Port (not "MIDIIN2"/"MIDIOUT2"/"User"/"External")
    if let Some((idx, name)) = candidates.iter().find(|(_, n)| {
        let lower = n.to_ascii_lowercase();
        lower.contains("push 3")
            && !lower.contains("user")
            && !lower.contains("external")
            && !lower.contains("midiin2")
            && !lower.contains("midiout2")
            && !lower.contains("midiin3")
            && !lower.contains("midiout3")
    }) {
        return Ok((*idx, name.clone()));
    }

    // Fallback: any port mentioning "push"
    if let Some((idx, name)) = candidates
        .iter()
        .find(|(_, n)| n.to_ascii_lowercase().contains("push"))
    {
        return Ok((*idx, name.clone()));
    }

    Err("No Ableton Push 3 MIDI port found. Run `push3-probe info` to inspect ports.".into())
}

fn run_midi(
    seconds: u64,
    enable_mpe: bool,
    port_substr: Option<&str>,
    save_path: Option<&std::path::Path>,
    show_active_sensing: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut midi_in = MidiInput::new("push3-probe-in")?;
    midi_in.ignore(Ignore::None);
    let in_ports = midi_in.ports();
    let (in_idx, in_name) =
        select_push3_live_port(&in_ports, |p| midi_in.port_name(p), port_substr)?;

    let midi_out = MidiOutput::new("push3-probe-out")?;
    let out_ports = midi_out.ports();
    let (out_idx, out_name) =
        select_push3_live_port(&out_ports, |p| midi_out.port_name(p), port_substr)?;

    println!("MIDI IN : {in_name}");
    println!("MIDI OUT: {out_name}");

    let writer: Option<Arc<Mutex<BufWriter<File>>>> = match save_path {
        Some(path) => {
            let file = File::create(path)?;
            println!("Saving captured events to {}", path.display());
            Some(Arc::new(Mutex::new(BufWriter::new(file))))
        }
        None => None,
    };

    let start = Instant::now();
    let writer_cb = writer.clone();
    let _in_conn = midi_in.connect(
        &in_ports[in_idx],
        "push3-probe-listen",
        move |_stamp_us, msg, ()| {
            // Push 3 emits 0xFE Active Sensing every ~270 ms; hide by default for clean captures.
            if !show_active_sensing && msg == [0xFE] {
                return;
            }
            let elapsed_ms = start.elapsed().as_millis();
            let raw_hex = format_hex(msg);
            let summary = format_midi_summary(msg);
            println!("[{elapsed_ms:6} ms] {summary:<56} | {raw_hex}");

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

    let mut out_conn = midi_out.connect(&out_ports[out_idx], "push3-probe-send")?;

    // Send Live Mode + Universal Device Identity Inquiry
    out_conn.send(&set_midi_mode(MidiMode::Live))?;
    out_conn.send(&device_identity_request())?;
    println!("Sent: Live Mode (0x0A 00) + MIDI Device Identity Request.");

    if enable_mpe {
        out_conn.send(&set_aftertouch_mode(AftertouchMode::Mpe))?;
        out_conn.send(&set_per_pad_pitch_bend(true))?;
        println!("Sent: MPE Mode (0x1E 02) + Per-Pad Pitch Bend Enable (0x26 07 08 02 00).");
    }

    println!(
        "Listening for {seconds}s... Touch pads, turn/click/tilt Jog Wheel, press Push 3 buttons!"
    );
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
    // Standard Push palette indices (vibrant colors across rows/columns)
    const PALETTE: [u8; 8] = [127, 3, 9, 13, 21, 33, 45, 57];

    let midi_out = MidiOutput::new("push3-probe-led-out")?;
    let out_ports = midi_out.ports();
    let (out_idx, out_name) =
        select_push3_live_port(&out_ports, |p| midi_out.port_name(p), port_substr)?;

    println!("Lighting 8x8 pad rainbow on: {out_name}");
    let mut out_conn = midi_out.connect(&out_ports[out_idx], "push3-probe-led")?;
    out_conn.send(&set_midi_mode(MidiMode::Live))?;

    for row in 0..8u8 {
        for col in 0..8u8 {
            if let Some(note) = coords_to_pad_note(row, col) {
                let color = PALETTE[((row + col) % 8) as usize];
                out_conn.send(&[0x90, note, color])?;
            }
        }
    }

    println!("Holding rainbow for 3 seconds...");
    thread::sleep(Duration::from_secs(3));

    for row in 0..8u8 {
        for col in 0..8u8 {
            if let Some(note) = coords_to_pad_note(row, col) {
                out_conn.send(&[0x90, note, 0])?;
            }
        }
    }
    println!("LED test complete (pads cleared).");
    Ok(())
}
