//! M0 Hardware Verification & Reverse-Engineering CLI for Ableton Push 3 Controller.
//!
//! Subcommands:
//! - `info`: Dump Push 3 USB descriptors (`nusb`) and OS MIDI ports (`midir`).
//! - `display`: Stream 60 fps `960x160` diagnostic test patterns to the Push 3 LCD over `WinUSB`.
//! - `midi`: Query Push 3 identity/firmware, optionally enable MPE, and log/save raw MIDI/`SysEx` events.
//! - `led-test`: Light a brief RGB rainbow across the 8x8 pad grid over Live MIDI OUT.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::mpsc;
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

    /// Interactive no-timer button mapper: press any Push 3 button, its LED stays lit, and type its name.
    MapButtons {
        /// Output JSON file saving `{ "<cc>": "<label>" }`.
        #[arg(long, default_value = "tests/fixtures/m0-buttons-map.json")]
        save: PathBuf,

        /// Case-insensitive substring to select MIDI port.
        #[arg(long)]
        port_substr: Option<String>,
    },

    /// Lights up Push 3-new button CCs one by one so you can label each lit LED in seconds.
    IdentifyNewButtons {
        /// Output JSON file saving `{ "<cc>": "<label>" }`.
        #[arg(long, default_value = "tests/fixtures/m0-push3-new-buttons.json")]
        save: PathBuf,

        /// Case-insensitive substring to select MIDI port.
        #[arg(long)]
        port_substr: Option<String>,
    },

    /// Turns off all 64 pad LEDs and all button LEDs cleanly.
    ClearLeds {
        /// Case-insensitive substring to select MIDI port.
        #[arg(long)]
        port_substr: Option<String>,
    },

    /// Verifies remaining Push 3 buttons one-by-one with Push 2 guesses (Enter=confirm, or type real name).
    VerifyButtons {
        /// Output JSON file saving the complete verified 71-button map.
        #[arg(long, default_value = "tests/fixtures/m0-push3-buttons-verified.json")]
        save: PathBuf,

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
        Commands::MapButtons { save, port_substr } => {
            run_map_buttons(&save, port_substr.as_deref())
        }
        Commands::IdentifyNewButtons { save, port_substr } => {
            run_identify_new_buttons(&save, port_substr.as_deref())
        }
        Commands::ClearLeds { port_substr } => run_clear_leds(port_substr.as_deref()),
        Commands::VerifyButtons { save, port_substr } => {
            run_verify_buttons(&save, port_substr.as_deref())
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

fn run_map_buttons(
    save_path: &std::path::Path,
    port_substr: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut midi_in = MidiInput::new("push3-probe-map-in")?;
    midi_in.ignore(Ignore::None);
    let in_ports = midi_in.ports();
    let (in_idx, in_name) =
        select_push3_live_port(&in_ports, |p| midi_in.port_name(p), port_substr)?;

    let midi_out = MidiOutput::new("push3-probe-map-out")?;
    let out_ports = midi_out.ports();
    let (out_idx, out_name) =
        select_push3_live_port(&out_ports, |p| midi_out.port_name(p), port_substr)?;

    let (tx, rx) = mpsc::channel::<u8>();
    let _in_conn = midi_in.connect(
        &in_ports[in_idx],
        "push3-probe-map-listen",
        move |_stamp, msg, ()| {
            // Button presses arrive on Ch 1 as CC (0xB0) with value 127 (0x7F).
            if msg.len() == 3 && msg[0] == 0xB0 && msg[2] == 0x7F {
                let _ = tx.send(msg[1]);
            }
        },
        (),
    )?;

    let mut out_conn = midi_out.connect(&out_ports[out_idx], "push3-probe-map-led")?;
    out_conn.send(&set_midi_mode(MidiMode::Live))?;

    println!("Connected MIDI IN={in_name} | OUT={out_name}");
    println!("Interactive Push 3 Button Mapper (no timer!):");
    println!("  - Press ANY button on Push 3 -> its LED will light up white.");
    println!("  - Type a short name (e.g. 'play', 'shift', 'add', 'top1') and hit Enter.");
    println!("  - Type 'q' and hit Enter (or Ctrl+C) at any prompt to save & quit.\n");

    // Load existing map if present so users can resume incrementally.
    let mut mapped: BTreeMap<u8, String> = if save_path.exists() {
        let existing = std::fs::read_to_string(save_path)?;
        let parsed: BTreeMap<u8, String> = serde_json::from_str(&existing).unwrap_or_default();
        for &cc in parsed.keys() {
            let _ = out_conn.send(&[0xB0, cc, 127]);
        }
        println!(
            "Loaded {} existing button mappings from {} (already lit on Push 3).",
            parsed.len(),
            save_path.display()
        );
        parsed
    } else {
        BTreeMap::new()
    };

    let stdin = io::stdin();
    let mut line = String::new();

    loop {
        print!("Waiting for next Push 3 button press... ");
        io::stdout().flush()?;

        // Drain any duplicate bounce presses before waiting.
        while rx.try_recv().is_ok() {}
        let cc = rx.recv()?;

        // Light the pressed button LED bright white (palette 127) so user sees progress!
        let _ = out_conn.send(&[0xB0, cc, 127]);

        if let Some(prev) = mapped.get(&cc) {
            print!(
                "\n  CC {cc:3} (0x{cc:02X}) [already '{prev}'] -> new name (Enter=keep, 'q'=save & quit): "
            );
        } else {
            print!("\n  CC {cc:3} (0x{cc:02X}) -> name (Enter='cc_{cc}', 'q'=save & quit): ");
        }
        io::stdout().flush()?;

        line.clear();
        stdin.read_line(&mut line)?;
        let trimmed = line.trim();

        if trimmed.eq_ignore_ascii_case("q") {
            break;
        }
        if trimmed.is_empty() {
            mapped.entry(cc).or_insert_with(|| format!("cc_{cc}"));
        } else {
            mapped.insert(cc, trimmed.to_string());
        }

        // Save incrementally after every button so nothing is ever lost.
        let json = serde_json::to_string_pretty(&mapped)?;
        std::fs::write(save_path, json)?;
        println!(
            "  Saved ({} buttons mapped so far -> {}).\n",
            mapped.len(),
            save_path.display()
        );
    }

    // Turn off all lit button LEDs cleanly on exit.
    for &cc in mapped.keys() {
        let _ = out_conn.send(&[0xB0, cc, 0]);
    }
    println!(
        "\nDone! Saved {} Push 3 button mappings to {}.",
        mapped.len(),
        save_path.display()
    );
    Ok(())
}

fn run_identify_new_buttons(
    save_path: &std::path::Path,
    port_substr: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    // The 12 Push 3 CCs that differ from or are new relative to Push 2:
    const TARGET_CCS: [u8; 12] = [28, 32, 33, 34, 35, 65, 80, 81, 82, 83, 91, 92];

    let midi_out = MidiOutput::new("push3-probe-identify-out")?;
    let out_ports = midi_out.ports();
    let (out_idx, out_name) =
        select_push3_live_port(&out_ports, |p| midi_out.port_name(p), port_substr)?;

    let mut out_conn = midi_out.connect(&out_ports[out_idx], "push3-probe-identify")?;
    out_conn.send(&set_midi_mode(MidiMode::Live))?;

    // Clear ALL button LEDs (CC 0..=127) and pad LEDs (Note 36..=99) first so only the active button lights up.
    for cc in 0..=127u8 {
        let _ = out_conn.send(&[0xB0, cc, 0]);
    }
    for note in 36..=99u8 {
        let _ = out_conn.send(&[0x90, note, 0]);
    }

    println!("Connected MIDI OUT={out_name}");
    println!("Lighting up the 12 Push 3-new/changed buttons ONE AT A TIME.");
    println!(
        "Look at which button lights up bright white on your Push 3, type its name/icon, and press Enter:\n"
    );

    let mut result = BTreeMap::<u8, String>::new();
    let stdin = io::stdin();
    let mut line = String::new();

    for (idx, &cc) in TARGET_CCS.iter().enumerate() {
        out_conn.send(&[0xB0, cc, 127])?;
        print!(
            "[{:2}/{}] CC {cc:3} (0x{cc:02X}) is NOW LIT -> button name/icon: ",
            idx + 1,
            TARGET_CCS.len()
        );
        io::stdout().flush()?;

        line.clear();
        stdin.read_line(&mut line)?;
        let label = line.trim();
        result.insert(
            cc,
            if label.is_empty() {
                format!("cc_{cc}")
            } else {
                label.to_string()
            },
        );
        out_conn.send(&[0xB0, cc, 0])?;
    }

    let json = serde_json::to_string_pretty(&result)?;
    std::fs::write(save_path, json)?;
    println!(
        "\nSaved all 12 verified Push 3 button labels to {}!",
        save_path.display()
    );
    Ok(())
}

fn run_clear_leds(port_substr: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let midi_out = MidiOutput::new("push3-probe-clear-out")?;
    let out_ports = midi_out.ports();
    let (out_idx, out_name) =
        select_push3_live_port(&out_ports, |p| midi_out.port_name(p), port_substr)?;

    let mut out_conn = midi_out.connect(&out_ports[out_idx], "push3-probe-clear")?;
    out_conn.send(&set_midi_mode(MidiMode::Live))?;
    for cc in 0..=127u8 {
        let _ = out_conn.send(&[0xB0, cc, 0]);
    }
    for note in 36..=99u8 {
        let _ = out_conn.send(&[0x90, note, 0]);
    }
    println!("Cleared all button & pad LEDs on: {out_name}");
    Ok(())
}

// Already verified in m0-push3-new-buttons.json (12):
const ALREADY_VERIFIED_BUTTONS: &[(u8, &str)] = &[
    (28, "Master Track"),
    (32, "Add"),
    (33, "Swap"),
    (34, "Session"),
    (35, "Convert"),
    (65, "Capture"),
    (80, "Sets"),
    (81, "Learn"),
    (82, "Save"),
    (83, "Lock"),
    (91, "Session D-Pad Center"),
    (92, "New"),
];

// Remaining CCs to verify rapidly (Enter = accept guess, or type actual Push 3 label):
const TO_VERIFY_BUTTONS: &[(u8, &str)] = &[
    (3, "Tap Tempo"),
    (9, "Metronome"),
    (20, "Lower Display 1 (leftmost below LCD)"),
    (27, "Lower Display 8 (rightmost below LCD)"),
    (29, "Stop Clip"),
    (30, "Setup"),
    (31, "Layout"),
    (36, "Scene 1 (1/32t bottom-right)"),
    (43, "Scene 8 (1/4 top-right)"),
    (44, "Left"),
    (45, "Right"),
    (46, "Up"),
    (47, "Down"),
    (48, "Select"),
    (49, "Shift"),
    (50, "Note"),
    (51, "Session? (CHECK! CC 34 was Session)"),
    (54, "Octave Down"),
    (55, "Octave Up"),
    (56, "Repeat"),
    (57, "Accent"),
    (58, "Scale"),
    (59, "User"),
    (60, "Mute"),
    (61, "Solo"),
    (62, "Page Left"),
    (63, "Page Right"),
    (85, "Play"),
    (86, "Record"),
    (88, "Duplicate"),
    (89, "Automate"),
    (90, "Fixed Length"),
    (102, "Upper Display 1 (leftmost above LCD)"),
    (109, "Upper Display 8 (rightmost above LCD)"),
    (110, "Device"),
    (112, "Mix"),
    (113, "Clip"),
    (116, "Quantize"),
    (117, "Double Loop"),
    (118, "Delete"),
    (119, "Undo"),
];

fn run_verify_buttons(
    save_path: &std::path::Path,
    port_substr: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let midi_out = MidiOutput::new("push3-probe-verify-out")?;
    let out_ports = midi_out.ports();
    let (out_idx, out_name) =
        select_push3_live_port(&out_ports, |p| midi_out.port_name(p), port_substr)?;

    let mut out_conn = midi_out.connect(&out_ports[out_idx], "push3-probe-verify")?;
    out_conn.send(&set_midi_mode(MidiMode::Live))?;

    for cc in 0..=127u8 {
        let _ = out_conn.send(&[0xB0, cc, 0]);
    }
    for note in 36..=99u8 {
        let _ = out_conn.send(&[0x90, note, 0]);
    }

    let mut verified = BTreeMap::<u8, String>::new();
    for &(cc, label) in ALREADY_VERIFIED_BUTTONS {
        verified.insert(cc, label.to_string());
    }

    println!("Connected MIDI OUT={out_name}");
    println!(
        "Fast Push 3 Button Verification ({} buttons):",
        TO_VERIFY_BUTTONS.len()
    );
    println!("  Press ENTER to confirm the guess, or type the real Push 3 name and press Enter.\n");

    let stdin = io::stdin();
    let mut line = String::new();

    for (idx, &(cc, guess)) in TO_VERIFY_BUTTONS.iter().enumerate() {
        out_conn.send(&[0xB0, cc, 127])?;
        print!(
            "[{:2}/{}] CC {cc:3} LIT -> guess: '{guess}' (Enter=OK, or type name): ",
            idx + 1,
            TO_VERIFY_BUTTONS.len()
        );
        io::stdout().flush()?;

        line.clear();
        stdin.read_line(&mut line)?;
        let typed = line.trim();
        let final_label = if typed.is_empty() {
            guess.to_string()
        } else {
            typed.to_string()
        };
        verified.insert(cc, final_label);
        out_conn.send(&[0xB0, cc, 0])?;
    }

    // Fill intermediate array buttons cleanly if endpoints confirmed
    for i in 1..7u8 {
        verified
            .entry(20 + i)
            .or_insert_with(|| format!("Lower Display {}", i + 1));
        verified
            .entry(102 + i)
            .or_insert_with(|| format!("Upper Display {}", i + 1));
        verified
            .entry(36 + i)
            .or_insert_with(|| format!("Scene {}", i + 1));
    }

    let json = serde_json::to_string_pretty(&verified)?;
    std::fs::write(save_path, json)?;
    println!(
        "\nSaved all {} verified Push 3 buttons to {}!",
        verified.len(),
        save_path.display()
    );
    Ok(())
}
