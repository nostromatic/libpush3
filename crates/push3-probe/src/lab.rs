//! Interactive Push 3 hardware verification lab (`sharpness`, `hw-verify`, `mpe-sweep`, `hotplug`).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use push3_core::constants::{DISPLAY_HEIGHT, DISPLAY_WIDTH};
use push3_core::sysex::{AftertouchMode, build_ableton_sysex};
use push3_core::{
    ConnectionState, LedAnimation, LedColor, PadCoord, Push3Button, Push3Error, Push3Event,
    Push3Session, Rgb8, SessionConfig,
};
use push3_ui::{Color, FontFace, Push3Canvas, TextAlign, Theme};

use crate::midi_io::format_hex;

/// Minimal zero-AA 5x7 pixel-exact bitmap glyph table (uppercase + digits + basic punctuation).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        _ => [0x00; 7],
    }
}

fn put_px(rgba: &mut [u8], x: usize, y: usize, rgb: [u8; 3]) {
    if x < DISPLAY_WIDTH && y < DISPLAY_HEIGHT {
        let idx = (y * DISPLAY_WIDTH + x) * 4;
        rgba[idx] = rgb[0];
        rgba[idx + 1] = rgb[1];
        rgba[idx + 2] = rgb[2];
        rgba[idx + 3] = 255;
    }
}

fn draw_pixel_text(rgba: &mut [u8], text: &str, x0: usize, y0: usize, scale: usize, rgb: [u8; 3]) {
    let mut cx = x0;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5usize {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            put_px(rgba, cx + rx * scale + sx, y0 + ry * scale + sy, rgb);
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

/// Applies contrast sharpening on a text-only region over dark background `#121418`
/// to simulate crisp gamma-corrected / hinted glyph stems.
fn sharpen_text_region(rgba: &mut [u8], x0: usize, y0: usize, w: usize, h: usize) {
    for y in y0..(y0 + h).min(DISPLAY_HEIGHT) {
        for x in x0..(x0 + w).min(DISPLAY_WIDTH) {
            let idx = (y * DISPLAY_WIDTH + x) * 4;
            let lum = u16::from(rgba[idx]) + u16::from(rgba[idx + 1]) + u16::from(rgba[idx + 2]);
            // Background is ~60 sum; sharpen mid-gray AA fringes toward crisp white/background
            if lum > 90 && lum < 680 {
                for ch in 0..3 {
                    let v = f32::from(rgba[idx + ch]) / 255.0;
                    // S-curve contrast boost
                    let boosted = if v > 0.36 {
                        (v.powf(0.55)).min(1.0)
                    } else {
                        (v * 0.45).max(0.07)
                    };
                    #[allow(clippy::cast_sign_loss)]
                    let out = (boosted * 255.0).round() as u8;
                    rgba[idx + ch] = out;
                }
            }
        }
    }
}

/// Test B: Renders a 5-column 1:1 physical pixel & typography sharpness comparison on Push 3 LCD.
#[allow(clippy::too_many_lines)]
pub fn run_sharpness_lab(seconds: u64) -> Result<(), Box<dyn std::error::Error>> {
    println!("Opening Push 3 Display Sharpness & Typography Lab (`Push3Session::open_direct`)...");
    let session = Push3Session::open_direct(SessionConfig::default())?;
    let mut canvas = Push3Canvas::new();
    let theme = Theme::default();

    canvas.clear(Color::rgb(12, 14, 18));

    // Column dividers (1px crisp vertical dividers)
    let cols = [
        (0.0, 154.0),
        (156.0, 198.0),
        (356.0, 198.0),
        (556.0, 198.0),
        (756.0, 200.0),
    ];
    for &(x, w) in &cols {
        canvas.fill_rect(x, 0.0, w, 22.0, Color::rgb(26, 30, 38));
        canvas.draw_line(x + w, 0.0, x + w, 160.0, 1.0, Color::rgb(52, 58, 70));
    }

    // Column 2: Current unhinted fontdue 12.5px / 13px
    canvas.draw_text(
        "A: CURRENT",
        160.0,
        16.0,
        190.0,
        FontFace::Sans,
        13.0,
        TextAlign::Center,
        theme.accent,
    );
    canvas.draw_text(
        "Cutoff",
        164.0,
        50.0,
        182.0,
        FontFace::Sans,
        12.5,
        TextAlign::Left,
        theme.text_primary,
    );
    canvas.draw_text(
        "1370 Hz",
        164.0,
        74.0,
        182.0,
        FontFace::Mono,
        13.0,
        TextAlign::Left,
        theme.text_primary,
    );
    canvas.draw_text(
        "Resonance",
        164.0,
        106.0,
        182.0,
        FontFace::Sans,
        12.5,
        TextAlign::Left,
        theme.text_muted,
    );
    canvas.draw_text(
        "-6.0 dB  32%",
        164.0,
        130.0,
        182.0,
        FontFace::Mono,
        12.0,
        TextAlign::Left,
        theme.text_primary,
    );

    // Column 3: Integer-snapped + contrast-sharpened AA (14px / 15px)
    canvas.draw_text(
        "B: CRISP AA",
        360.0,
        16.0,
        190.0,
        FontFace::Sans,
        14.0,
        TextAlign::Center,
        Color::rgb(86, 224, 142),
    );
    canvas.draw_text(
        "Cutoff",
        364.0,
        50.0,
        182.0,
        FontFace::Sans,
        14.0,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
    );
    canvas.draw_text(
        "1370 Hz",
        364.0,
        76.0,
        182.0,
        FontFace::Mono,
        15.0,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
    );
    canvas.draw_text(
        "Resonance",
        364.0,
        108.0,
        182.0,
        FontFace::Sans,
        14.0,
        TextAlign::Left,
        Color::rgb(210, 216, 228),
    );
    canvas.draw_text(
        "-6.0 dB  32%",
        364.0,
        134.0,
        182.0,
        FontFace::Mono,
        14.0,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
    );

    // Column 5: Larger 16px snapped + crisp AA
    canvas.draw_text(
        "D: LARGE 16PX",
        760.0,
        16.0,
        192.0,
        FontFace::Sans,
        14.0,
        TextAlign::Center,
        Color::rgb(64, 206, 255),
    );
    canvas.draw_text(
        "Cutoff",
        764.0,
        52.0,
        186.0,
        FontFace::Sans,
        16.0,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
    );
    canvas.draw_text(
        "1370 Hz",
        764.0,
        82.0,
        186.0,
        FontFace::Mono,
        17.0,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
    );
    canvas.draw_text(
        "Resonance",
        764.0,
        114.0,
        186.0,
        FontFace::Sans,
        16.0,
        TextAlign::Left,
        Color::rgb(210, 216, 228),
    );
    canvas.draw_text(
        "-6.0 dB",
        764.0,
        142.0,
        186.0,
        FontFace::Mono,
        17.0,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
    );

    let mut rgba = canvas.rgba_bytes().to_vec();

    // Sharpen columns B & D
    sharpen_text_region(&mut rgba, 356, 24, 198, 136);
    sharpen_text_region(&mut rgba, 756, 24, 200, 136);

    // Column 1 (0..154): Pure 1:1 physical pixel grid patterns
    draw_pixel_text(&mut rgba, "1:1 PIXEL", 12, 7, 1, [255, 190, 60]);
    // 1px vertical alternating stripes
    for y in 28..68 {
        for x in 10..74 {
            let c = if x % 2 == 0 {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            };
            put_px(&mut rgba, x, y, c);
        }
    }
    // 1px horizontal alternating stripes
    for y in 28..68 {
        let c = if y % 2 == 0 {
            [255, 255, 255]
        } else {
            [0, 0, 0]
        };
        for x in 82..146 {
            put_px(&mut rgba, x, y, c);
        }
    }
    // 1px checkerboard
    for y in 76..118 {
        for x in 10..74 {
            let c = if (x + y) % 2 == 0 {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            };
            put_px(&mut rgba, x, y, c);
        }
    }
    // 1px RGB subpixel bars
    for y in 76..118 {
        for x in 82..146 {
            let c = match (x - 82) % 3 {
                0 => [255, 0, 0],
                1 => [0, 255, 0],
                _ => [0, 0, 255],
            };
            put_px(&mut rgba, x, y, c);
        }
    }
    draw_pixel_text(&mut rgba, "1PX LINES", 12, 132, 1, [200, 210, 220]);
    draw_pixel_text(&mut rgba, "CHECKER + RGB", 12, 145, 1, [160, 170, 185]);

    // Column 4 (556..754): Pure 1:1 hard-pixel bitmap font (zero anti-aliasing!)
    draw_pixel_text(&mut rgba, "C: PIXEL BITMAP", 566, 7, 1, [255, 130, 220]);
    draw_pixel_text(&mut rgba, "CUTOFF 1X 5X7", 564, 34, 1, [255, 255, 255]);
    draw_pixel_text(&mut rgba, "1370 HZ  -6.0 DB", 564, 48, 1, [110, 240, 255]);
    draw_pixel_text(&mut rgba, "CUTOFF", 564, 72, 2, [255, 255, 255]);
    draw_pixel_text(&mut rgba, "1370 HZ", 564, 96, 2, [120, 245, 170]);
    draw_pixel_text(&mut rgba, "RESONANCE 32%", 564, 128, 1, [220, 225, 235]);
    draw_pixel_text(&mut rgba, "ZERO AA BLUR", 564, 142, 1, [255, 190, 80]);

    session.submit_rgba(&rgba)?;
    println!("Displaying 5-column Sharpness Lab on Push 3 LCD for {seconds}s:");
    println!("  [Col 1] 1:1 Pixel stripes & checkerboard (check for crispness / no scaling moire)");
    println!("  [Col 2] A: Current unhinted fontdue 12.5px / 13px");
    println!("  [Col 3] B: Integer-snapped + contrast-sharpened 14px / 15px");
    println!("  [Col 4] C: Pure 1:1 hard-pixel bitmap font (1x 5x7 & 2x 10x14, zero AA)");
    println!("  [Col 5] D: Larger 16px / 17px contrast-sharpened");
    thread::sleep(Duration::from_secs(seconds));
    println!(
        "Sharpness lab complete ({} frames sent).",
        session.frames_sent()
    );
    Ok(())
}

/// Test C: Verifies LCD backlight ramp (`0x08`), LED brightness ramp (`0x06`),
/// native hardware Pulse/Blink animations (with & without MIDI Clock `0xF8`),
/// and Custom 24-bit RGB Palette upload (`0x03` + `0x05`).
#[allow(clippy::too_many_lines)]
pub fn run_hw_verify() -> Result<(), Box<dyn std::error::Error>> {
    println!("Opening Push 3 Hardware Verification Suite (`Push3Session::open_direct`)...");
    let mut session = Push3Session::open_direct(SessionConfig::default())?;
    let mut canvas = Push3Canvas::new();
    let theme = Theme::default();

    let render_banner = |canvas: &mut Push3Canvas, title: &str, subtitle: &str, accent: Color| {
        canvas.clear(Color::rgb(18, 22, 28));
        canvas.fill_rounded_rect(24.0, 20.0, 912.0, 120.0, 10.0, Color::rgb(30, 36, 46));
        canvas.stroke_rounded_rect(24.0, 20.0, 912.0, 120.0, 10.0, 2.5, accent);
        canvas.draw_text(
            title,
            40.0,
            74.0,
            880.0,
            FontFace::Sans,
            22.0,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
        );
        canvas.draw_text(
            subtitle,
            40.0,
            112.0,
            880.0,
            FontFace::Mono,
            15.0,
            TextAlign::Center,
            accent,
        );
    };

    // Phase 1: Display Backlight Brightness Ramp (SysEx 0x08)
    println!("\n[Phase 1/4] LCD Backlight Brightness Ramp (SysEx 0x08: 255 -> 16 -> 255)...");
    render_banner(
        &mut canvas,
        "PHASE 1: LCD BRIGHTNESS RAMP (0x08)",
        "Watch screen dim down to minimum and brighten back to 100%",
        theme.accent,
    );
    session.submit_rgba(canvas.rgba_bytes())?;
    for step in (0u8..=24).chain((0u8..=24).rev()) {
        let brightness = (255u16 - u16::from(step) * 10).max(15) as u8;
        session.set_display_brightness(brightness)?;
        thread::sleep(Duration::from_millis(60));
    }
    session.set_display_brightness(255)?;

    // Phase 2: LED Brightness Ramp (SysEx 0x06)
    println!("[Phase 2/4] LED Brightness Ramp (SysEx 0x06: 127 -> 8 -> 127)...");
    render_banner(
        &mut canvas,
        "PHASE 2: LED BRIGHTNESS RAMP (0x06)",
        "Watch 8x8 pads dim down and brighten back to 100%",
        Color::rgb(255, 195, 64),
    );
    session.submit_rgba(canvas.rgba_bytes())?;
    for row in 0..8u8 {
        for col in 0..8u8 {
            if let Some(pad) = PadCoord::new(row, col) {
                session.leds_mut().set_pad(
                    pad,
                    if row < 4 {
                        LedColor::WHITE
                    } else {
                        LedColor::ORANGE
                    },
                );
            }
        }
    }
    session.flush_leds()?;
    for step in (0u8..=20).chain((0u8..=20).rev()) {
        let brightness = (127u16 - u16::from(step) * 6).max(7) as u8;
        session.set_led_brightness(brightness)?;
        thread::sleep(Duration::from_millis(70));
    }
    session.set_led_brightness(127)?;

    // Phase 3: Native Hardware LED Animations (Pulse & Blink)
    println!(
        "[Phase 3/4] Hardware LED Animations (Rows 0..3: Solid / Pulse1/4 / Pulse1/16 / Blink1/8)..."
    );
    println!("            First 2s WITHOUT MIDI Clock, then 3s WITH 120 BPM MIDI Clock (0xF8)!");
    render_banner(
        &mut canvas,
        "PHASE 3: HARDWARE LED PULSE & BLINK",
        "Row 0=Solid | Row 1=Pulse1/4 | Row 2=Pulse1/16 | Row 3=Blink1/8",
        Color::rgb(86, 224, 142),
    );
    session.submit_rgba(canvas.rgba_bytes())?;
    session.leds_mut().clear_all();
    let anim_rows = [
        (0u8, LedColor::animated(33, LedAnimation::Solid)),
        (1u8, LedColor::animated(21, LedAnimation::PulseQuarter)),
        (2u8, LedColor::animated(9, LedAnimation::Pulse16th)),
        (3u8, LedColor::animated(3, LedAnimation::Blink8th)),
    ];
    for (row, color) in anim_rows {
        for col in 0..8u8 {
            if let Some(pad) = PadCoord::new(row, col) {
                session.leds_mut().set_pad(pad, color);
            }
        }
    }
    session.flush_leds()?;
    thread::sleep(Duration::from_secs(2));
    println!("            -> Starting 120 BPM MIDI Clock (0xF8, 24 PPQN)...");
    let clk_start = Instant::now();
    while clk_start.elapsed() < Duration::from_secs(3) {
        session.send_raw_midi(&[0xF8])?;
        thread::sleep(Duration::from_micros(20_833)); // 120 BPM @ 24 PPQN
    }

    // Phase 4: Custom 24-bit RGB Palette Upload (SysEx 0x03 + 0x05)
    println!(
        "[Phase 4/4] Custom 24-bit RGB Palette Upload (SysEx 0x03 + 0x05 -> slots 100..107)..."
    );
    render_banner(
        &mut canvas,
        "PHASE 4: CUSTOM 24-BIT RGB PALETTE (0x03)",
        "Top 4 pad rows showing custom uploaded neon VCV cable colors",
        Color::rgb(255, 80, 190),
    );
    session.submit_rgba(canvas.rgba_bytes())?;
    let custom_rgb = [
        Rgb8::new(255, 0, 170),   // Neon Magenta
        Rgb8::new(170, 255, 0),   // Electric Lime
        Rgb8::new(0, 220, 180),   // Mint Teal
        Rgb8::new(255, 90, 40),   // Coral Orange
        Rgb8::new(90, 120, 255),  // Periwinkle Blue
        Rgb8::new(255, 220, 40),  // Sun Yellow
        Rgb8::new(200, 70, 255),  // Ultraviolet
        Rgb8::new(255, 255, 255), // Pure White
    ];
    for (i, rgb) in custom_rgb.iter().enumerate() {
        let slot = 100 + i as u8;
        session.set_palette_entry(slot, *rgb, 0)?;
    }
    session.reapply_palette()?;
    session.leds_mut().clear_all();
    for row in 4..8u8 {
        for col in 0..8u8 {
            if let Some(pad) = PadCoord::new(row, col) {
                session.leds_mut().set_pad(pad, LedColor::solid(100 + col));
            }
        }
    }
    session.flush_leds()?;
    thread::sleep(Duration::from_secs(4));

    session.leds_mut().clear_all();
    let _ = session.flush_leds();
    println!("\nHardware verification complete!");
    Ok(())
}

/// Test D: Interactive Push 3 MPE `0x26` `SysEx` sweep & live X/Y/Z glide monitor.
#[allow(clippy::too_many_lines)]
pub fn run_mpe_sweep(
    seconds: u64,
    save_path: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("Opening Push 3 MPE Cross-Pad Glide Sweep (`Push3Session::open_direct`)...");
    let mut session = Push3Session::open_direct(SessionConfig::default())?;
    let mut canvas = Push3Canvas::new();
    let mut writer = match save_path {
        Some(p) => {
            println!("Logging MPE events to {}", p.display());
            Some(BufWriter::new(File::create(p)?))
        }
        None => None,
    };

    let mut mode_idx: u8 = 2; // Start on 0x26 07 08 02 00 (default MPE + per-pad bend)
    let mode_labels = [
        "1: 0x26=00 (Bend OFF)",
        "2: 0x26=01 (Mode 01)",
        "3: 0x26=02 (Bend ON)",
        "4: 0x1E=01 (Poly AT)",
    ];

    let apply_mode =
        |session: &mut Push3Session, idx: u8| -> Result<(), Box<dyn std::error::Error>> {
            match idx {
                0 => {
                    session.set_aftertouch_mode(AftertouchMode::Mpe, false)?;
                    println!("-> Switched to MPE + 0x26 07 08 00 00 (Per-pad Pitch Bend OFF)");
                }
                1 => {
                    session.set_aftertouch_mode(AftertouchMode::Mpe, false)?;
                    let cmd = build_ableton_sysex(0x26, &[0x07, 0x08, 0x01, 0x00]);
                    session.send_raw_midi(&cmd)?;
                    println!(
                        "-> Switched to MPE + {} (Mode 0x01 probe)",
                        format_hex(&cmd)
                    );
                }
                2 => {
                    session.set_aftertouch_mode(AftertouchMode::Mpe, true)?;
                    println!("-> Switched to MPE + 0x26 07 08 02 00 (Per-pad Pitch Bend ON)");
                }
                _ => {
                    session.set_aftertouch_mode(AftertouchMode::Poly, false)?;
                    println!("-> Switched to Classic Polyphonic Aftertouch (0x1E 01, non-MPE)");
                }
            }
            for i in 0..4u8 {
                session.leds_mut().set_button(
                    Push3Button::UpperDisplay(i),
                    if i == idx {
                        LedColor::WHITE
                    } else {
                        LedColor::DIM_WHITE
                    },
                );
            }
            session.flush_leds()?;
            Ok(())
        };

    apply_mode(&mut session, mode_idx)?;
    println!("Glide across pads for {seconds}s! Press Upper Display buttons 1..4 to switch modes.");

    let start = Instant::now();
    let mut events = Vec::with_capacity(64);
    let mut last_event_text = String::from("Press & glide across pads...");

    while start.elapsed() < Duration::from_secs(seconds) {
        events.clear();
        session.drain_events(&mut events);
        for ev in &events {
            match *ev {
                Push3Event::Button {
                    button: Push3Button::UpperDisplay(i),
                    pressed: true,
                } if i < 4 => {
                    mode_idx = i;
                    apply_mode(&mut session, mode_idx)?;
                }
                Push3Event::PadPress {
                    pad,
                    velocity,
                    channel,
                } => {
                    session.leds_mut().set_pad(pad, LedColor::CYAN);
                    last_event_text = format!("PRESS ch={channel} pad={pad} vel={velocity:.2}");
                    println!("[{:5} ms] {last_event_text}", start.elapsed().as_millis());
                }
                Push3Event::PadRelease { pad, channel, .. } => {
                    session.leds_mut().set_pad(pad, LedColor::OFF);
                    last_event_text = format!("RELEASE ch={channel} pad={pad}");
                    println!("[{:5} ms] {last_event_text}", start.elapsed().as_millis());
                }
                Push3Event::MpePitchBend {
                    channel,
                    normalized,
                    raw_14bit,
                } => {
                    last_event_text =
                        format!("X-BEND ch={channel} {normalized:+.3} (raw={raw_14bit})");
                }
                Push3Event::MpeSlide {
                    channel,
                    normalized,
                    raw_7bit,
                } => {
                    last_event_text =
                        format!("Y-SLIDE ch={channel} {normalized:.2} (cc74={raw_7bit})");
                }
                Push3Event::MpePressure {
                    channel,
                    normalized,
                    ..
                } => {
                    last_event_text = format!("Z-PRESS ch={channel} {normalized:.2}");
                }
                Push3Event::PadPolyAftertouch { pad, pressure } => {
                    last_event_text = format!("POLY-AT pad={pad} {pressure:.2}");
                }
                _ => {}
            }
            if let Some(ref mut w) = writer {
                let _ = writeln!(w, "[{:5} ms] {ev}", start.elapsed().as_millis());
            }
        }
        let _ = session.flush_leds();

        // Render live MPE HUD on LCD
        canvas.clear(Color::rgb(14, 16, 22));
        for (i, label) in mode_labels.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let x = (i as f32) * 240.0 + 4.0;
            let active = i as u8 == mode_idx;
            canvas.fill_rounded_rect(
                x,
                2.0,
                232.0,
                22.0,
                4.0,
                if active {
                    Color::rgb(52, 60, 76)
                } else {
                    Color::rgb(24, 28, 36)
                },
            );
            canvas.draw_text(
                label,
                x + 6.0,
                17.0,
                220.0,
                FontFace::Mono,
                12.0,
                TextAlign::Center,
                if active {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(150, 158, 172)
                },
            );
        }

        let active_voices: Vec<_> = session.mpe().active_voices().collect();
        let status = format!(
            "Active MPE voices: {}   |   {last_event_text}",
            active_voices.len()
        );
        canvas.draw_text(
            &status,
            16.0,
            52.0,
            928.0,
            FontFace::Mono,
            14.0,
            TextAlign::Left,
            Color::rgb(255, 195, 64),
        );

        // Draw live X / Y / Z bars for the first active MPE voice (X scaled to +/-4 semitones)
        if let Some(v) = active_voices.first() {
            let semitones = v.x_bend * 48.0;
            let x_norm = ((semitones / 4.0) * 0.5 + 0.5).clamp(0.0, 1.0);
            let x_lbl = format!("X {semitones:+.1}st");
            let bars = [
                (x_lbl.as_str(), x_norm, Color::rgb(64, 206, 255)),
                (
                    "Y SLIDE",
                    v.y_slide.clamp(0.0, 1.0),
                    Color::rgb(86, 224, 142),
                ),
                (
                    "Z PRESS",
                    v.z_pressure.clamp(0.0, 1.0),
                    Color::rgb(255, 120, 64),
                ),
            ];
            for (idx, (lbl, val, col)) in bars.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let y = 72.0 + (idx as f32) * 26.0;
                canvas.draw_text(
                    lbl,
                    16.0,
                    y + 14.0,
                    80.0,
                    FontFace::Mono,
                    13.0,
                    TextAlign::Left,
                    Color::rgb(220, 225, 235),
                );
                canvas.fill_rounded_rect(104.0, y, 830.0, 18.0, 4.0, Color::rgb(28, 32, 42));
                canvas.fill_rounded_rect(104.0, y, (830.0 * val).max(4.0), 18.0, 4.0, *col);
            }
        }
        session.submit_rgba(canvas.rgba_bytes())?;
        thread::sleep(Duration::from_millis(16));
    }

    session.leds_mut().clear_all();
    let _ = session.flush_leds();
    if let Some(mut w) = writer {
        let _ = w.flush();
    }
    println!("MPE sweep complete.");
    Ok(())
}

/// Test E: Monitors USB hotplug disconnect/reconnect and Ableton Live `DeviceBusy` detection.
pub fn run_hotplug_probe(seconds: u64) {
    println!("Starting Push 3 Hotplug & DeviceBusy Monitor for {seconds}s...");
    println!(
        "Try unplugging & replugging USB-C mid-stream, or launching while Ableton Live is open."
    );

    let start = Instant::now();
    let mut session: Option<Push3Session> = None;
    let mut last_state = String::new();
    let mut canvas = Push3Canvas::new();
    let mut tick: u64 = 0;

    while start.elapsed() < Duration::from_secs(seconds) {
        let elapsed_ms = start.elapsed().as_millis();
        match session {
            Some(ref s) => {
                if s.connection_state() == ConnectionState::Disconnected {
                    let msg =
                        "DISCONNECTED (USB transport error detected — dropping handle & polling)";
                    if last_state != msg {
                        println!("[{elapsed_ms:5} ms] {msg}");
                        last_state = msg.into();
                    }
                    session = None;
                } else {
                    canvas.clear(Color::rgb(14, 24, 20));
                    let info = format!(
                        "CONNECTED — HOTPLUG TEST ACTIVE  (frames: {}, t={:.1}s)",
                        s.frames_sent(),
                        start.elapsed().as_secs_f32()
                    );
                    canvas.draw_text(
                        &info,
                        20.0,
                        74.0,
                        920.0,
                        FontFace::Mono,
                        16.0,
                        TextAlign::Center,
                        Color::rgb(90, 240, 150),
                    );
                    canvas.draw_text(
                        "Unplug USB-C now to verify clean disconnect + automatic reconnect!",
                        20.0,
                        112.0,
                        920.0,
                        FontFace::Sans,
                        14.0,
                        TextAlign::Center,
                        Color::rgb(210, 220, 228),
                    );
                    let _ = s.submit_rgba(canvas.rgba_bytes());
                    let msg = "CONNECTED";
                    if last_state != msg {
                        println!("[{elapsed_ms:5} ms] CONNECTED — streaming live frames!");
                        last_state = msg.to_string();
                    }
                }
            }
            None => match Push3Session::open_direct(SessionConfig::default()) {
                Ok(s) => {
                    println!("[{elapsed_ms:5} ms] RECONNECTED — Push 3 opened cleanly!");
                    last_state = "CONNECTED".to_string();
                    session = Some(s);
                }
                Err(Push3Error::DeviceBusy) => {
                    let msg =
                        "BUSY (Push 3 USB display held exclusively — e.g. Ableton Live is open)";
                    if last_state != msg {
                        println!("[{elapsed_ms:5} ms] {msg}");
                        last_state = msg.into();
                    }
                    thread::sleep(Duration::from_millis(450));
                }
                Err(Push3Error::DeviceNotFound) => {
                    let msg = "NOT_FOUND (waiting for Push 3 USB-C...)";
                    if last_state != msg {
                        println!("[{elapsed_ms:5} ms] {msg}");
                        last_state = msg.into();
                    }
                    thread::sleep(Duration::from_millis(450));
                }
                Err(err) => {
                    let msg = format!("IO_WAIT ({err})");
                    if last_state != msg {
                        println!("[{elapsed_ms:5} ms] {msg}");
                        last_state = msg;
                    }
                    thread::sleep(Duration::from_millis(450));
                }
            },
        }
        tick += 1;
        let _ = tick;
        thread::sleep(Duration::from_millis(50));
    }

    println!("Hotplug monitor complete.");
}
