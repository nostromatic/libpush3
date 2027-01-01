# libpush3

**Rust library & C11/C++17 SDK for Ableton Push 3 Controller integration: 60 fps USB display, MPE pads, RGB LEDs, jog wheel, touch-sensitive encoders, and Ableton Live takeover bridge.**

- **Pure Safe Rust:** `#![forbid(unsafe_code)]` across `push3-core`, `push3-ui`, `push3-sim`, and `push3-probe`, plus a panic-safe C11/C++17 FFI facade (`push3-ffi`).
- **Zero `libusb`, Zero Zadig, Pure Apache-2.0:** Talks directly to native OS USB (**WinUSB** via `nusb`) alongside Ableton Live's official signed Windows driver without breaking Live.
- **Hardware Verified:** 960×160 color LCD at ~60 fps, 64 RGB MPE pads (X/Y/Z, ±48 st cross-pad glide), Jog Wheel, 10 touch-sensitive encoders, touchstrip, and all 71 physical buttons verified on Ableton Push 3 Controller (Firmware `v1.0 build 91`).

---

## Support Matrix

| Hardware | Windows 11 | Linux | macOS |
|---|---|---|---|
| **Push 3 Controller** (USB-C) | **Supported** *(verified)* | **Planned** | **Open to contributions** *(no Mac available to test)* |
| **Push 2** | Not supported | Not supported | Not supported |
| **Push 3 Standalone** | Not supported | Not supported | Not supported |

---

## Quick Start (Try It on Push 3 in 60 Seconds)

Plug in your Push 3 Controller via USB-C with **Ableton Live closed** so USB and MIDI ports are free:

```bash
git clone git@github.com:nostromatic/libpush3.git
cd libpush3

# 1. Inspect USB descriptors & MIDI ports
cargo run --release -p push3-probe -- info

# 2. Stream 60 fps 960x160 color bars to the Push 3 LCD
cargo run --release -p push3-probe -- display --seconds 5 --pattern bars

# 3. Light up an 8x8 RGB rainbow across the pads
cargo run --release -p push3-probe -- led-test

# 4. Run the interactive 60 fps push3-ui showcase on the Push 3 LCD
cargo run --release -p push3-probe -- ui-demo --seconds 20

# 5. Or launch the desktop Push 3 simulator (no hardware required)
cargo run --release -p push3-sim

# 6. Monitor live decoded MPE pads, Jog Wheel, encoders & buttons
cargo run --release -p push3-probe -- midi --mpe --seconds 20
```

> **Windows:** Do **not** install Zadig. Follow the [Windows Setup Guide](docs/dev-setup-windows.md) (MSYS2 `MINGW64` + Rust `stable-x86_64-pc-windows-gnu`).

---

## Quick Rust API Example

```rust
use push3_core::{
    DisplayWireFrame, PadCoord,
    constants::RGBA_FRAME_BYTES,
    decode_midi_event,
    sysex::{AftertouchMode, MidiMode, set_aftertouch_mode, set_midi_mode, set_per_pad_pitch_bend},
};

// 1. Encode a 960x160 RGBA8888 framebuffer into Push 3 wire format (BGR565 + XOR)
let rgba = vec![0u8; RGBA_FRAME_BYTES];
let mut wire = DisplayWireFrame::new();
wire.encode_rgba(&rgba)?;
// Transmit `wire.header()` (discrete 16-byte USB bulk packet), then `wire.payload()` (327,680 B).

// 2. Build Push 3 SysEx initialization commands (Live Mode + native MPE)
let init_live = set_midi_mode(MidiMode::Live);
let init_mpe  = set_aftertouch_mode(AftertouchMode::Mpe);
let init_bend = set_per_pad_pitch_bend(true);

// 3. Decode raw MIDI/SysEx into strongly typed events
if let Some(event) = decode_midi_event(&[0xB0, 85, 127]) {
    println!("{event}"); // Button Play pressed=true
}

// 4. Validated 8x8 pad coordinates (row 0 = bottom, col 0 = left)
let bottom_left = PadCoord::new(0, 0).unwrap();
assert_eq!(bottom_left.to_note(), 36);
```

---

## Workspace Layout

```text
libpush3/
├── crates/
│   ├── push3-core/          # Protocol codecs, transports, Push3Session, LedSurface, MpeTracker, EncoderBank
│   ├── push3-ui/            # Headless CPU 2D renderer (tiny-skia + 1:1 pixel font) & 8-column widgets
│   ├── push3-ffi/           # Panic-safe C11/C++17 ABI facade (staticlib + cdylib, cbindgen)
│   ├── push3-sim/           # Desktop Push 3 simulator (winit + softbuffer)
│   └── push3-probe/         # Hardware diagnostic & verification CLI
├── bridges/ableton-m4l/     # [M2] Ableton Live Max for Live takeover bridge
├── include/push3/push3.h    # Auto-generated C11/C++17 header (`just headers`)
├── tests/fixtures/          # Real Push 3 Controller hardware captures (replayed in cargo test)
├── tests/golden/            # Deterministic 960x160 golden-image PNG UI baselines
└── docs/                    # Protocol reference, specification & Windows setup
```

---

## Roadmap

| Milestone | Status | Scope |
|---|---|---|
| **M0 — Hardware Verification & Codecs** | **Done** | Verified 960×160 `BGR565+XOR` + discrete 16-byte `FF CC AA 88` header (~60 fps via `nusb`), all 71 buttons, Jog Wheel, 10 encoders, touchstrip, multi-voice MPE, hardware capture fixtures, `push3-probe`. |
| **M1 — Core Library, Headless UI, C11 SDK & Simulator** | **Done** | `DisplayTransport`/`MidiTransport` traits, threaded 60 fps `Push3Session` with keepalive & hotplug recovery, `LedSurface` dirty-diff + custom 24-bit RGB palette & animations, `MpeTracker` + ±48 st `MpeBendMode`, `EncoderBank` ballistics, `push3-ui` + golden PNG tests, `push3-ffi` C11/C++17 SDK, `push3-sim` desktop simulator. |
| **M2 — Ableton Live M4L Bridge & Multi-OS** | *Planned* | `bridges/ableton-m4l/` (`grab_control` + Live 13 `live.push` over Shared Memory + UDP IPC), Linux support (`usbdevfs` + ALSA), and community-contributed macOS support (`IOKit` + CoreMIDI). |

---

## Documentation & Contributing

Run the local quality gate before committing:

```bash
just check
```

- [Push 3 Protocol Reference](docs/protocol.md) — Verified USB display, MIDI/SysEx, MPE, buttons & WinUSB details
- [Specification & Verification Plan](docs/spec.md) — Requirements (`REQ-LIB-*`, `REQ-M4L-*`), architecture decisions & test pyramid
- [Windows Setup Guide](docs/dev-setup-windows.md) — CLI setup with MSYS2 `MINGW64` + Rust GNU (no Zadig)
- [Contributing Guide](CONTRIBUTING.md)

---

## Acknowledgements

Warm thanks to the open-source projects and authors whose work inspired `libpush3` and made Push protocol research possible:

- [**Ableton/push-interface**](https://github.com/Ableton/push-interface) & [**Ableton/push2-display-with-juce**](https://github.com/Ableton/push2-display-with-juce) — Ableton's official Push display wire protocol, SysEx documentation, and streaming reference.
- [**danielknng/push3-protocol-docs**](https://github.com/danielknng/push3-protocol-docs) — Community documentation of Push 3 MIDI, SysEx, and MPE deltas.
- [**git-moss/DrivenByMoss**](https://github.com/git-moss/DrivenByMoss) — Battle-tested Push 3 MPE SysEx and controller integration reference.
- [**federico-pepe/push-tethered-app**](https://github.com/federico-pepe/push-tethered-app) — Tethered Push 2/3 display and hardware protocol reference.
- [**ffont/push2-python**](https://github.com/ffont/push2-python) — Clean API design and software simulator approach that inspired `push3-sim`.
- [**mbracher/push2_display**](https://github.com/mbracher/push2_display) — Clean Rust trait-based Push display abstraction.
- [**nusb**](https://github.com/kevinmehall/nusb), [**midir**](https://github.com/Boddlnagg/midir), and [**tiny-skia**](https://github.com/linebender/tiny-skia) — The pure-Rust crates that make zero-`libusb`, zero-Zadig, Apache-2.0 Push 3 support possible.

---

## License

Licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE).
