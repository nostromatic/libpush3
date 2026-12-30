# libpush3

> **Status:** Specification & Architecture Phase (No implementation code yet — strictly SDD/ADR-first)  
> **Target Hardware:** Ableton Push 3 **Controller Mode** (tethered USB; *not* Standalone)  
> **Stack:** Pure **Rust** Cargo workspace (`#![forbid(unsafe_code)]` outside FFI) + auto-generated **C11 ABI (`push3.h`)**  
> **License:** Apache License 2.0 (zero GPL/LGPL dependencies)  
> **Platform Rollout:** Windows (Phase 1) → macOS (Phase 2) → Linux (Phase 3)

---

## Overview

**`libpush3`** is a standalone, DAW-agnostic, reusable Rust library and C11 SDK for full programmatic control of the **Ableton Push 3 Controller**—including its 960×160 color LCD display, 64 MPE pads, 11 touch-sensitive encoders, jog wheel, touchstrip, buttons, and RGB LEDs.

It is designed for **any** Rust, C/C++, Python, Go, C#, or audio plugin project (with [`vcv-push3`](../vcv-push3/README.md) as its flagship VCV Rack 2 consumer) and includes a generic **Ableton Live Max for Live takeover bridge** (`bridges/ableton-m4l/`) so any `libpush3`-powered VST can cleanly take over Push 3 inside Ableton Live without driver or USB hacks.

### Workspace Layout

```text
libpush3/
├── crates/
│   ├── push3-core/          # Protocol, SysEx/MPE codec, BGR565+XOR, Transport traits
│   │                        #   + nusb (WinUSB/IOKit/usbdevfs) + midir + M4L IPC
│   ├── push3-ui/            # Headless CPU 2D renderer (tiny-skia + fontdue + resvg)
│   │                        #   + 8-column Push 3 widget toolkit
│   ├── push3-ffi/           # Isolated C11 ABI (cdylib + staticlib) + cbindgen -> push3.h
│   ├── push3-probe/         # M0 CLI USB/MIDI sniffer & hardware verification tool
│   └── push3-sim/           # Pure-Rust desktop Push 3 simulator (winit + softbuffer)
├── include/push3/           # Auto-generated C11 header (push3.h)
├── bridges/ableton-m4l/     # M4 generic Ableton Live M4L takeover bridge (grab_control + live.push)
├── tests/
│   ├── fixtures/            # Captured M0 Push 3 protocol traces
│   └── golden/              # Deterministic 960x160 golden-image PNG baselines
└── docs/                    # Prior-art research, stack proposal, SDD specs & ADRs
```

---

## Key Architecture Highlights

- **Zero-LGPL Native USB (`nusb`):** Direct WinUSB / IOKit / usbdevfs bulk OUT streaming—binds cleanly to Ableton's official signed Windows display driver with **no Zadig** and never breaks Ableton Live.
- **Headless 60 fps CPU Display Engine (`tiny-skia` + `fontdue`):** Zero OpenGL, zero runtime JIT (`PROT_EXEC`), safe inside closed VST windows and macOS Hardened Runtime DAWs.
- **Universal Transport Abstraction (`DisplayTransport` + `MidiTransport`):**
  1. `DirectUsbMidiTransport` (`nusb` + `midir`)
  2. `AbletonM4LBridgeTransport` (`bridges/ableton-m4l/` Shared Memory + UDP loopback)
  3. `SimulatorTransport` (headless golden tests + `push3-sim` desktop window)
- **Local-First TDD & SDD:** `cargo test`, `proptest`, golden-image PNG diffs, `criterion` benchmarks, `cargo clippy`, `cargo deny check licenses`, and `#[ignore = "hil"]` hardware tests.

---

## Documentation Index

- [Windows CLI Development Setup Guide](docs/dev-setup-windows.md)
- [Prior-Art, GitHub Landscape & Push 3 Protocol Research](docs/research/prior-art-and-protocol.md)
- [Technology Stack Proposal & License Audit](docs/architecture/stack-proposal.md)
- [SPEC-01: `libpush3` Reusable Library Specification](docs/specs/01-libpush3-spec.md)
- [SPEC-03: Ableton Live Max for Live Takeover Bridge Specification](docs/specs/03-ableton-m4l-bridge-spec.md)
- [SPEC-04: Local-First TDD, SDD & Verification Plan](docs/specs/04-tdd-sdd-verification-plan.md)
- [Architecture Decision Records (ADRs)](docs/adr/README.md)
- [Contributing Guide](CONTRIBUTING.md) | [Apache License 2.0](LICENSE)
