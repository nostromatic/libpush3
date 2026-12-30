# libpush3

**Rust library & C SDK for full Ableton Push 3 Controller integration: USB display, MPE pads, RGB LEDs, jog wheel, and Ableton Live takeover bridge.**

- **100% Pure Safe Rust** (`#![forbid(unsafe_code)]` across `push3-core` & `push3-ui`)
- **Zero `libusb`, Zero Zadig, Pure Apache-2.0:** Talks directly to native OS USB (**WinUSB** on Windows via `nusb`, **IOKit** on macOS, **usbdevfs** on Linux) — works alongside Ableton Live's official signed Windows driver without breaking Live.
- **Verified on Real Hardware:** 960×160 color LCD streaming at **~60 fps**, 64 RGB MPE pads (X/Y/Z), Jog Wheel (capacitive touch, rotate, click, left/right tilt), 10 touch-sensitive encoders, touchstrip, and all **71 physical buttons** empirically verified against Ableton Push 3 Controller (Firmware `v1.0 build 91`).

> **Scope:** Ableton Push 3 **Controller Mode** (tethered USB). Push 2 and Push 3 Standalone OS internals are out of scope.  
> **Example Downstream Consumer:** [`vcv-push3`](https://github.com/nostromatic/vcv-push3) (separate project).

---

## Try It on Your Push 3 in 60 Seconds

Plug in your Push 3 Controller via USB-C (with **Ableton Live closed** so USB/MIDI ports are free), then run:

```bash
git clone git@github.com:nostromatic/libpush3.git
cd libpush3

# 1. Inspect USB descriptors & MIDI ports
cargo run --release -p push3-probe -- info

# 2. Stream 60 fps 960x160 color bars to the Push 3 LCD
cargo run --release -p push3-probe -- display --seconds 5 --pattern bars

# 3. Light up an 8x8 RGB rainbow across the pads
cargo run --release -p push3-probe -- led-test

# 4. Stream the interactive 60 fps `push3-ui` showcase directly to your Push 3 LCD
cargo run --release -p push3-probe -- ui-demo --seconds 20

# 5. Or launch the desktop Push 3 simulator (no hardware required!)
cargo run --release -p push3-sim

# 6. Monitor live decoded MPE pads, Jog Wheel, encoders & buttons
cargo run --release -p push3-probe -- midi --mpe --seconds 20
```

> **Windows Contributors:** Do **not** install Zadig. Follow the CLI-first [Windows Setup Guide](docs/dev-setup-windows.md) (MSYS2 `MINGW64` + Rust `stable-x86_64-pc-windows-gnu`).

---

## Quick Rust API Example (`push3-core`)

```rust
use push3_core::{
    DisplayWireFrame, PadCoord, Push3Button, Push3Event,
    constants::RGBA_FRAME_BYTES,
    decode_midi_event,
    sysex::{AftertouchMode, MidiMode, set_aftertouch_mode, set_midi_mode, set_per_pad_pitch_bend},
};

// 1. Encode a 960x160 RGBA8888 framebuffer into Push 3 USB wire format (BGR565 + XOR, zero alloc)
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

// 4. Work with validated 8x8 pad coordinates (row 0 = bottom, col 0 = left)
let bottom_left = PadCoord::new(0, 0).unwrap();
assert_eq!(bottom_left.to_note(), 36);
```

---

## Project Status & Roadmap

| Milestone | Status | Deliverables |
|---|---|---|
| **M0 — Hardware Verification & Core Codecs** | **Done** | Verified 960×160 BGR565 + discrete 16-byte `FF CC AA 88` header (~60 fps via `nusb`), all 71 buttons, Jog Wheel, 10 encoders, touchstrip, multi-voice MPE, `push3-core` codecs + 2,442-event real HW fixture replay suite, `push3-probe` CLI. |
| **M1 — Reusable Core Library, Headless UI, C11 SDK & Simulator** | **Done** | `DisplayTransport`/`MidiTransport` traits, threaded 60 fps `Push3Session` (`nusb` + `midir`) with keepalive & hotplug recovery, `LedSurface` dirty-diff + custom 24-bit RGB palette & animations, `MpeTracker` + verified ±48 st `MpeBendMode`, `EncoderBank` ballistics (`Shift` fine / resolution presets / acceleration), `push3-ui` headless CPU renderer (`tiny-skia` + crisp 1:1 pixel typography) + golden PNG tests, panic-safe `push3-ffi` C11/C++17 SDK (`include/push3/push3.h`), `push3-sim` desktop simulator, and `push3-probe` interactive lab (`ui-demo`, `sharpness`, `hw-verify`, `mpe-sweep`, `hotplug`). |
| **M2 — Ableton Live Max for Live Bridge & Multi-OS** | *Planned* | `bridges/ableton-m4l/` (`grab_control` + Live 13 `live.push` Shared Memory + UDP IPC transport), macOS (`IOKit` + CoreMIDI), Linux (`usbdevfs` + ALSA). |

---

## Workspace Structure

```text
libpush3/
├── crates/
│   ├── push3-core/          # Protocol codecs, transports, Push3Session, LedSurface, MpeTracker, EncoderBank
│   ├── push3-ui/            # Headless CPU 2D renderer (tiny-skia + 1:1 pixel font) & 8-column Push 3 widgets
│   ├── push3-ffi/           # Panic-safe C11/C++17 ABI facade (staticlib + cdylib, cbindgen)
│   ├── push3-sim/           # Pure-Rust desktop Push 3 simulator (winit + softbuffer)
│   └── push3-probe/         # Hardware diagnostic & verification lab CLI (info, display, ui-demo, sharpness, hw-verify, mpe-sweep, hotplug)
├── bridges/ableton-m4l/     # [M2] Generic Ableton Live Max for Live takeover bridge
├── include/push3/push3.h    # Auto-generated C11/C++17 header (`just headers`)
├── tests/fixtures/          # Real Push 3 Controller M0 hardware captures (replayed in cargo test!)
├── tests/golden/            # Deterministic 960x160 golden-image PNG UI regression baselines
└── docs/                    # Protocol research, stack proposal, SDD specs, ADRs & Windows setup
```

---

## For Contributors

This project uses **Spec-Driven Development (SDD)**, **ADRs**, and **local-first TDD** (no CI required). Run the full local quality gate before committing:

```bash
just check
# Equivalent to:
#   cargo fmt --all -- --check
#   cargo clippy --workspace --all-targets -- -D warnings
#   cargo test --workspace && cargo test --workspace --doc
#   cargo deny check licenses
```

### Documentation Index
- [Windows CLI Development Setup Guide](docs/dev-setup-windows.md)
- [Contributing Guide](CONTRIBUTING.md)
- [Prior-Art & Empirically Verified Push 3 Protocol Reference](docs/research/prior-art-and-protocol.md)
- [Technology Stack & Apache-2.0 License Audit](docs/architecture/stack-proposal.md)
- [SPEC-01: `libpush3` Library Specification](docs/specs/01-libpush3-spec.md)
- [SPEC-03: Ableton Live Max for Live Bridge Specification](docs/specs/03-ableton-m4l-bridge-spec.md)
- [SPEC-04: Local-First TDD, SDD & Verification Plan](docs/specs/04-tdd-sdd-verification-plan.md)
- [Architecture Decision Records (ADRs)](docs/adr/README.md)

---

## License

Licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE). Every dependency is Apache-2.0 compatible (verified locally via `cargo deny check licenses`).
