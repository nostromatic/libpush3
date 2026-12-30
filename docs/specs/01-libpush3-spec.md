# SPEC-01: `libpush3` Reusable Hardware, Display & UI Library

> **Status:** Active v0.3 (Milestones M0–M1 Implemented & Hardware Verified — Rust-First + C11 ABI)  
> **License:** Apache License 2.0  
> **Scope:** Ableton Push 3 **Controller Mode** only (tethered USB). Push 2 and Push 3 Standalone OS internals are explicitly out of scope.

---

## 1. Purpose & Design Goals

`libpush3` is a standalone, zero-LGPL, cross-platform **Rust Cargo workspace** (with an auto-generated **C11 ABI** in `include/push3/push3.h` via `cbindgen`) enabling *any* desktop application, DAW plugin, audio engine, or creative coding tool (in Rust, C/C++, Python, Go, C#, or Max) to communicate natively with an **Ableton Push 3 Controller**—driving its 960×160 color LCD display, 64 MPE pads, 11 touch-sensitive encoders, jog wheel, touchstrip, buttons, and RGB LEDs.

It is organized into five clean workspace crates:
1. **`push3-core`** (`#![forbid(unsafe_code)]`): Transport traits, threaded 60 fps USB display encoder/streamer (`nusb`), MIDI/SysEx/MPE protocol codec (`midir`), LED dirty-diff & custom RGB palette engine, `EncoderBank` ballistics, and hotplug state machine.
2. **`push3-ui`** (`#![forbid(unsafe_code)]`): Headless CPU 2D canvas (`tiny-skia` + crisp 1:1 pixel bitmap typography + optional `fontdue` vector faces) and 8-column Push 3 widget toolkit (parameter dials, lists, scopes, sequencer grids, toast overlays).
3. **`push3-ffi`**: Isolated C11/C++17 ABI boundary (`cdylib` + `staticlib`) with `cbindgen` header generation (`include/push3/push3.h`) and mandatory `std::panic::catch_unwind` guards.
4. **`push3-probe`**: CLI hardware verification, interactive UI showcase, and protocol capture lab (`info`, `display`, `ui-demo`, `sharpness`, `hw-verify`, `mpe-sweep`, `hotplug`, `midi`, `led-test`, `clear-leds`).
5. **`push3-sim`**: Pure-Rust desktop interactive Push 3 simulator (`winit` + `softbuffer`) for hardware-free development.

---

## 2. Functional Requirements (`push3-core`)

### 2.1 Device Discovery, Hotplug & Lifecycle

- **`REQ-LIB-001` (Push 3 Controller Discovery):** `push3-core` shall detect connected Ableton Push 3 Controller hardware matching USB VID `0x2982` and PID `0x1969` via `nusb` alongside its corresponding OS MIDI Live Port (`Ableton Push 3 Live Port` / platform equivalent) via `midir`.
- **`REQ-LIB-002` (Zero-Zadig Windows Compatibility):** On Windows, `nusb`'s native WinUSB backend shall bind directly to Ableton's official signed Push display WinUSB interface without requiring users to install Zadig or replace drivers.
- **`REQ-LIB-003` (Graceful Contention Handling):** If another application (such as Ableton Live) holds exclusive access to the USB display endpoint or MIDI Live Port, `push3-core` shall return a typed `Push3Error::DeviceBusy` / `PUSH3_ERR_DEVICE_BUSY` status—never panic, hang, or terminate external processes—and allow clean fallback to `AbletonM4LBridgeTransport`.
- **`REQ-LIB-004` (Automatic Hotplug & Reconnection):** `push3-core` shall detect USB unplug, power-cycle, and reconnect events, emit connection state events (`Disconnected`, `Connecting`, `Connected`, `Busy`), and automatically re-sync LED states, MPE configuration, and display streaming upon reconnection.

### 2.2 Display Framebuffer & Streaming

- **`REQ-LIB-010` (Native Resolution & Pixel Formats):** `push3-core` shall accept source framebuffers of exact dimensions `960 × 160` in `RGBA8888`, `BGRA8888`, or pre-packed `BGR565`.
- **`REQ-LIB-011` (Wire Encoding):** `push3-core` shall convert input frames into Push 3 wire format: 16-byte frame header (magic bytes verified in M0) followed by `160` rows × `2048`-byte stride (`327,680` payload bytes), applying the 4-byte repeating XOR mask (`0xE7, 0xF3, 0xE7, 0xFF`).
- **`REQ-LIB-012` (Non-Blocking 60 fps Pacing & Keepalive):** A dedicated display transport thread shall pace frame transmissions up to 60 fps using `nusb` asynchronous bulk OUT transfers (native WinUSB / IOKit / usbdevfs) and automatically re-send keepalive frames within `< 1000 ms` when idle so the Push 3 hardware LCD never times out or blanks.
- **`REQ-LIB-013` (Triple Buffering & Lock-Free Submission):** Frame submission shall be wait-free / bounded (< 0.2 ms) via triple-buffered swap slots (`rtrb` / atomic slot swap) so callers never block on USB I/O.
- **`REQ-LIB-014` (Display Brightness Control):** `push3-core` shall expose display backlight brightness control (`0..127` / normalized `0.0..1.0`) via Push 3 SysEx.

### 2.3 Controls, MPE, Encoders, Jog Wheel & LEDs

- **`REQ-LIB-020` (Unified Strongly Typed Hardware Event Model):** `push3-core` shall parse raw MIDI/SysEx into exhaustive Rust `enum Push3Event` variants:
  - `PadPress` / `PadRelease` (row `0..7`, col `0..7`, velocity `0..1`, release velocity `0..1`)
  - `PadMpeExpression` (row `0..7`, col `0..7`, X pitch-bend `-1..+1`, Y slide `0..1`, Z pressure `0..1`)
  - `EncoderTurn` (encoder ID `0..10`, signed relative delta) & `EncoderTouch` (pressed/released)
  - `JogWheel` (rotate signed delta, push press/release, tilt left/right press/release)
  - `Button` (exhaustive `Push3Button` enum for every physical Push 3 button, press/release)
  - `Touchstrip` (normalized position `0..1`, touch state)
  - `Pedal` (foot pedal 1/2 states)
- **`REQ-LIB-021` (MPE & Non-MPE Mode Switching):** `push3-core` shall support runtime switching between:
  - **MPE Mode:** Sends Push 3 MPE SysEx (`1E 02`) + per-pad pitch bend axis (`26 07 08 <00=Off|01=Vertical|02=Horizontal> 00`, ±48 semitones = `170.67` raw steps/pad), mapping per-pad channels `2..16` back to `(row, col)` coordinates with pre-`NoteOn` `CC 74` latching.
  - **Poly Aftertouch Mode:** Sends `1E 01`.
  - **Channel Aftertouch / Classic Mode:** Sends `1E 00`.
- **`REQ-LIB-024` (Configurable Encoder Ballistics):** `push3-core` shall provide reusable rotary encoder ballistics (`EncoderBank`) supporting user-selectable sensitivity presets (`Coarse` / `Medium` / `Fine` / `Custom`), `Shift` 10× fine precision mode, optional velocity acceleration, and discrete stepped detent accumulation.
- **`REQ-LIB-022` (RGB LED & Palette Management with Diffing):**
  - Maintain a shadow buffer of all 64 pad LEDs, all illuminated buttons, and the 31-segment touchstrip LEDs.
  - Support programmable RGB palette entries (`0..127`) via SysEx and LED animations (solid, pulse, blink synced to clock).
  - Flush **only changed LEDs** (dirty diffing) in batched frames to minimize MIDI bandwidth and prevent LED flicker.
- **`REQ-LIB-023` (Touchstrip Modes):** Support configuring the touchstrip as Pitch Bend (center-return), Mod Wheel (unipolar), or Custom Host-Controlled LED bar.

### 2.4 Transport Abstraction (`Push3Transport` Traits)

- **`REQ-LIB-030` (Pluggable Backends):** All hardware I/O shall sit behind Rust traits (`DisplayTransport` and `MidiTransport`) with three first-class implementations:
  1. `DirectUsbMidiTransport` (`nusb` + `midir`)
  2. `AbletonM4LBridgeTransport` (Local Shared Memory + UDP IPC — see SPEC-03)
  3. `SimulatorTransport` (In-memory headless test double + optional `winit`/`softbuffer` desktop window)

### 2.5 Public C11 ABI (`push3-ffi` & `push3.h`)

- **`REQ-LIB-040` (Stable Auto-Generated C ABI):** Every core capability (lifecycle, transport selection, event polling/callbacks, LED control, MPE configuration, raw framebuffer submission) shall be exposed via `extern "C"` opaque handles (`Push3Device*`) with explicit error codes (`Push3Status`) and `cbindgen`-generated `include/push3/push3.h`.
- **`REQ-LIB-041` (Panic-Free FFI Boundary):** Every `extern "C"` entry point shall wrap execution in `std::panic::catch_unwind` and convert any unexpected panic into `PUSH3_ERR_INTERNAL`—a Rust panic shall **never** unwind across FFI into a C/C++ host process.

---

## 3. Functional Requirements (`push3-ui`)

- **`REQ-LIB-050` (Headless CPU 2D Rendering):** `push3-ui` shall render exclusively on CPU into an offscreen `960 × 160` RGBA8888 `tiny-skia::Pixmap` using `tiny-skia` for anti-aliased vector graphics and a crisp 1:1 pixel bitmap font (`FontFace::Pixel` / `PixelBold`, plus optional `fontdue` vector faces), with zero GPU/OpenGL/window-system or runtime-JIT dependency.
- **`REQ-LIB-051` (Built-In Push 3 Widget Primitives):** Provide reusable, DPI-crisp 960×160 layout primitives matching Push 3's physical 8-column alignment (120 px per encoder column):
  - `ColumnHeaderBar` (aligned to top 8 display buttons)
  - `ColumnFooterBar` (aligned to bottom 8 display buttons)
  - `RotaryDialWidget` (parameter name, arc gauge, bipolar/unipolar fill, formatted value string, touched-state highlight, module accent color)
  - `ScrollableListWidget` (Jog Wheel–driven vertical/hierarchical menus with selection highlight & scroll indicators)
  - `StepSequencerView` (step grid, velocity/probability/mod-lock bar graphs, playhead cursor)
  - `WaveformScopeWidget` (real-time oscilloscope / CV trace / audio meter strip)
  - `ToastOverlayWidget` (non-blocking transient notifications)
- **`REQ-LIB-052` (Deterministic Rendering for Golden Tests):** Given identical widget state and embedded font assets, `push3-ui` shall produce bit-identical RGBA8888 frames across runs on the same platform, enabling automated local golden-image visual regression tests via `cargo test`.

---

## 4. Non-Functional Requirements & Performance Budgets

| Metric | Target Budget | Local Verification Method |
|---|---|---|
| Display frame rasterization (`push3-ui` 960×160) | **< 2.0 ms** p99 (target < 0.8 ms) | `criterion` benchmark |
| RGBA8888 → BGR565 + XOR frame encode | **< 0.3 ms** p99 | `criterion` benchmark |
| End-to-end pad/encoder event latency (MIDI in → callback) | **< 1.5 ms** | Timestamp instrumentation / HIL |
| Sustained display frame rate (Direct USB) | **60 fps** steady, 0 dropped audio buffers | HIL soak test (10 min) |
| Memory & thread safety | `#![forbid(unsafe_code)]` outside `push3-ffi`; zero panics across FFI | Rust compiler + `proptest` + `clippy` |
| License purity | 100% Apache-2.0 / MIT / BSD / Zlib / OFL | `cargo deny check licenses` |
