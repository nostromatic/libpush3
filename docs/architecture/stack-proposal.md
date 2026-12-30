# Technology Stack Proposal (Rust-First + Thin C++ VCV Shell)

> **License Mandate:** Apache License 2.0 across all first-party code and zero GPL/LGPL contamination in any crate or dependency.  
> **OS Roadmap:** Windows (Phase 1) → macOS Universal + Ableton VST (Phase 2) → Linux VCV Standalone (Phase 3).  
> **Engineering Style:** Local-first Spec-Driven Development (SDD) + Test-Driven Development (TDD) + Hardware-in-the-Loop (HIL). No CI pipeline for now—fast, self-contained local tooling.

---

## 1. Repository & Workspace Structure (Option B — 2 Clean Repositories)

We use **two independent Apache-2.0 repositories** checked out side-by-side locally (`libpush3/` and `vcv-push3/`):

```text
Repo 1: libpush3 (Apache-2.0 — Standalone Reusable Rust Workspace + C11 ABI + Ableton M4L Bridge)
├── Cargo.toml                 # Cargo workspace root
├── crates/
│   ├── push3-core/            # Protocol, SysEx/MPE codec, BGR565+XOR, Transport traits
│   │                          #   + nusb (USB display) + midir (MIDI/SysEx) + M4L IPC client
│   ├── push3-ui/              # Headless CPU 2D canvas (tiny-skia + fontdue + resvg)
│   │                          #   + Push 3 widget kit (dials, lists, seq grid, scopes)
│   ├── push3-ffi/             # Isolated C11 ABI (cdylib + staticlib) + cbindgen -> push3.h
│   ├── push3-probe/           # CLI USB/MIDI sniffer & M0 hardware verification tool
│   └── push3-sim/             # Pure-Rust desktop Push 3 simulator (winit + softbuffer)
├── include/push3/push3.h      # Auto-generated C11 header via cbindgen
├── bridges/ableton-m4l/       # Generic Ableton Live M4L takeover bridge (.amxd + shm external)
│                              #   Lives here so IPC wire format stays atomic with push3-core
│                              #   and benefits ALL libpush3 consumers (not only VCV Rack!)
├── deny.toml                  # Local cargo-deny Apache-2.0 license policy
└── justfile                   # Local dev shortcuts (test, check, probe, sim, headers)

Repo 2: vcv-push3 (Apache-2.0 — Single VCV Rack 2 Plugin: Core Hub + All Expanders)
├── engine/                    # Rust staticlib crate (`vcv-push3-engine`) consuming libpush3
│   ├── src/
│   │   ├── patch_browser.rs   # Zero-mouse VCV patch module browser state machine
│   │   ├── macro_bank.rs      # MIDI-CAT-style custom banks & scene snapshots
│   │   ├── mpe_allocator.rs   # 16-voice MPE / Scale / Chord / Drum / Split voice engine
│   │   ├── seq_engine.rs      # Sample-accurate multi-track sequencer & p-locks
│   │   ├── matrix_engine.rs   # 8x8 programmable trigger/toggle/CV/scene matrix
│   │   ├── screens/           # push3-ui screen views + golden-image PNG tests
│   │   └── ffi.rs             # Tiny opaque C11 FFI boundary (catch_unwind protected)
│   └── Cargo.toml             # crate-type = ["staticlib"] (target: x86_64-pc-windows-gnu)
├── src/                       # Thin (~15%) C++ VCV Rack 2 SDK shell
│   ├── plugin.cpp / plugin.hpp
│   └── modules/               # Push3Core.cpp, Push3MPE.cpp, Push3Seq.cpp, Push3Matrix.cpp
├── res/                       # SVG module panels
├── Makefile                   # Official VCV Rack SDK plugin.mk invoking cargo + linking .a
└── plugin.json                # VCV plugin manifest (license: "Apache-2.0")
```

---

## 2. Core Language, FFI & Toolchain Stack

| Layer | Technology | Rationale |
|---|---|---|
| **Core Library (`libpush3`)** | **Rust** (latest stable, `#![forbid(unsafe_code)]` outside `push3-ffi`) | Memory safety, exhaustive `enum` state machines for Push 3 protocol/sequencer/MPE, compile-time thread safety (`Send`/`Sync`), and effortless local TDD via Cargo. |
| **Universal C11 ABI** | **`cbindgen`** (build-time) → `include/push3/push3.h` | Exposes opaque handles (`Push3Device*`), explicit error codes, and `std::panic::catch_unwind` guards so C, C++, VCV Rack, Python, Go, C#, and Max externals consume `libpush3` cleanly. |
| **VCV Rack Engine (`vcv-push3-engine`)** | **Rust `staticlib`** (~85% of plugin logic) | Keeps all complex DSP/sequencer/MPE/browser/UI logic in safe, fast-tested Rust (`cargo test`), completely independent of VCV Rack GUI headers. |
| **VCV Rack SDK Shell (`src/`)** | **Thin C++17** (~15% glue) | VCV Rack 2 requires C++ `rack::Module`, `ModuleWidget`, `ParamHandle`, and `rack::history` subclasses. Shell remains minimal and delegates all logic across C FFI. |
| **Windows Build Toolchain** | **Rust `x86_64-pc-windows-gnu`** + **MSYS2 MinGW-w64 GCC** (`plugin.mk`) | VCV Rack 2 on Windows compiles with MSYS2 MinGW-w64. Compiling the Rust `staticlib` for `x86_64-pc-windows-gnu` guarantees seamless `.a` linking with `g++` (passing system libs from `cargo rustc -- --print native-static-libs`: `-lbcrypt -ladvapi32 -luserenv -lws2_32 -lntdll -lwinmm`). Standalone `libpush3` tools (`push3-probe`, `push3-sim`) also build cleanly on standard `x86_64-pc-windows-msvc` or `-gnu`. |
| **Distribution Note** | **Local `make install` & GitHub Releases (`.vcvplugin`)** | Official VCV Library build servers expect pure C++ Make plugins without `rustc`; local builds and GitHub Release binaries work seamlessly on Windows, macOS, and Linux. |

---

## 3. Hardware Transport Stack (Pure Rust, Zero LGPL)

| Subsystem | Proposed Crate / Tech | License | Why This Beats Alternatives |
|---|---|---|---|
| **USB Display Transport** | **`nusb`** (`kevinmehall/nusb`, modern v0.1.x+/v0.2+) | **MIT OR Apache-2.0** | **Pure Rust, zero `libusb`!** Directly calls native **WinUSB** (`winusb.dll`) on Windows, **IOKit** on macOS, and **usbdevfs** on Linux. Compiles cleanly on `x86_64-pc-windows-gnu` (MinGW), requires zero external DLLs, binds to Ableton's official signed Windows WinUSB driver (**no Zadig**), and eliminates ~1,000 lines of hand-written unsafe OS glue. |
| **MIDI / MPE / SysEx Transport** | **`midir`** (`Boddlnagg/midir`) behind `MidiTransport` trait | **MIT** | Battle-tested cross-platform real-time MIDI with full raw SysEx support. Uses **WinMM** by default on `x86_64-pc-windows-gnu` (`-lwinmm`), with optional `winrt` / `winmidi2` feature flags, **CoreMIDI** on macOS, and **ALSA** on Linux. |
| **Ableton Live VST Bridge (Phase 4)** | **Max for Live (`.amxd`)** in `libpush3/bridges/ableton-m4l/` using LOM `grab_control` + Live 13 `live.push` + Shared Memory & UDP loopback IPC | Apache-2.0 | 100% Ableton-native stability and instant return to Live UI; reusable by *any* `libpush3` host app or VST. |

---

## 4. Headless Display Rendering & UI Stack

| Component | Proposed Crate | License | Rationale |
|---|---|---|---|
| **2D Vector Rasterizer** | **`tiny-skia`** (Linebender) | **BSD-3-Clause** | Pure-Rust, SIMD-accelerated CPU software 2D renderer (~200 KiB footprint, compiles in seconds, zero OpenGL, **zero runtime JIT / `PROT_EXEC`** so macOS Ableton Live Hardened Runtime never blocks it). Renders 960×160 in **< 1 ms** at 60 fps—and keeps running when VCV Rack VST windows are closed. |
| **Font Rasterization** | **`fontdue`** (+ embedded **Inter** / **JetBrains Mono**, SIL OFL) | **MIT OR Apache-2.0 OR Zlib** | Blazing-fast pure-Rust glyph rasterizer tailored for crisp UI labels and numeric readouts at 960×160. |
| **Optional SVG Icons** | **`resvg`** (Linebender) | **MIT OR Apache-2.0** | Native companion to `tiny-skia` for crisp vector waveform/filter/MPE badges. |
| **Pixel Packing** | Pure-Rust **RGBA8888 → BGR565 + XOR (`0xFFE7F3E7`)** encoder | Apache-2.0 | Zero-unsafe slice transform in `push3-core`; < 0.1 ms/frame. |
| **Desktop Simulator (`push3-sim`)** | **`winit` + `softbuffer`** (dev binary only) | **Apache-2.0 / MIT** | Pure Rust cross-platform window displaying the virtual 960×160 LCD + clickable 8×8 MPE pads & encoders without external SDL2 DLLs. |

---

## 5. Threading, Concurrency & VCV Rack Real-Time Architecture

```text
[Audio DSP Thread (VCV C++ Module::process -> Rust FFI)]  <-- ZERO locks, ZERO alloc, ZERO I/O
      │  ▲
      │  │ rtrb Lock-Free SPSC Ring Buffers (pad/MPE/CC/param deltas; scope samples)
      ▼  │
[Control & MIDI Thread (Rust push3-core)]                 <-- midir I/O, state machine, LED diffing
      │
      │  Double-Buffered Atomic Snapshot (Send + Sync UI ViewModel)
      ▼
[Display Render & USB Thread (60 fps, Rust)]              <-- tiny-skia -> BGR565+XOR -> nusb / M4L IPC
```

---

## 6. Local-First SDD & TDD Tooling (No CI Required)

| Category | Local Tool | License | Role |
|---|---|---|---|
| **Unit & Integration Tests** | Built-in **`cargo test`** | MIT / Apache-2.0 | Runs all `push3-core`, `push3-ui`, and `vcv-push3-engine` tests locally in ~1–2 s. |
| **Property-Based Protocol Fuzzing** | **`proptest`** | MIT / Apache-2.0 | Fuzzes SysEx, MPE, LED diff, and IPC decoders against arbitrary/malformed byte streams locally. |
| **Golden-Image Display Tests** | **`png`** crate + deterministic pixel diff | MIT / Apache-2.0 | Renders every 960×160 screen view headlessly via `tiny-skia` and diffs against committed golden PNGs in `tests/golden/`. |
| **Micro-Benchmarks** | **`criterion`** | MIT / Apache-2.0 | Verifies frame rasterization (< 2 ms) and BGR565+XOR encode (< 0.3 ms) budgets locally. |
| **Hardware-in-the-Loop (HIL)** | `#[ignore = "hil"]` tests + `push3-probe` | Apache-2.0 | Executed on demand via `cargo test -- --ignored` when Push 3 is plugged in. |
| **Lint, Format & License Audit** | `cargo fmt`, `cargo clippy -- -D warnings`, **`cargo-deny`**, **`cargo-llvm-cov`** | MIT / Apache-2.0 | Enforces formatting, zero warnings, Apache-2.0 dependency purity, and local line coverage without CI. |
| **Local Task Runner** | **`just`** (`justfile`) | CC0-1.0 | Single-command local workflows: `just check`, `just test`, `just headers`, `just sim`, `just probe-ui`. |

---

## 7. Complete Dependency License Compatibility Audit

Every dependency is **100% Apache License 2.0 compatible** (zero GPL/LGPL, enforceable locally via `cargo deny check licenses`):

| Dependency | Scope | License | Static-Link Safe under Apache-2.0? |
|---|---|---|---|
| `nusb` (WinUSB / IOKit / usbdevfs) | `push3-core` runtime | MIT OR Apache-2.0 | Yes |
| `midir` (WinMM / WinRT / CoreMIDI / ALSA) | `push3-core` runtime | MIT | Yes |
| `rtrb` | `push3-core` / `vcv-push3-engine` runtime | MIT OR Apache-2.0 | Yes |
| `serde` / `serde_json` | `vcv-push3-engine` runtime | MIT OR Apache-2.0 | Yes |
| `tiny-skia` | `push3-ui` runtime | BSD-3-Clause | Yes |
| `fontdue` | `push3-ui` runtime | MIT OR Apache-2.0 OR Zlib | Yes |
| `resvg` (optional SVG icons) | `push3-ui` runtime | MIT OR Apache-2.0 | Yes |
| Built-in `pixel_font` + `Nunito-Bold` / `ShareTechMono` | `push3-ui` assets | Apache-2.0 / SIL OFL 1.1 | Yes |
| `winit` + `softbuffer` | `push3-sim` dev tool only | Apache-2.0 / MIT | Yes |
| `proptest`, `png`, `criterion` | Dev / tests only | MIT OR Apache-2.0 | Yes |
| `cbindgen` | Build-time header generator only | MPL-2.0 (tool only; not linked) | Yes |
| VCV Rack 2 SDK | Thin C++ shell boundary (`vcv-push3`) | GPLv3 + VCV Non-Commercial Plugin Exception | Yes (Apache-2.0 is GPLv3-compatible) |
