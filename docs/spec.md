# `libpush3` Specification, Architecture Decisions & Verification Plan

> **Status:** Active v0.4 (Milestones M0 & M1 Implemented & Hardware Verified; M2 Planned)  
> **License:** Apache License 2.0 (100% pure permissive dependency tree — zero GPL/LGPL)  
> **Scope:** Standalone, host-agnostic Ableton Push 3 **Controller Mode** (`VID 0x2982`, `PID 0x1969`) Rust library, headless UI engine, C11/C++17 SDK, simulator, and Max for Live takeover bridge.

---

## 1. Architecture & Key Decisions

`libpush3` is structured as a five-crate Rust workspace plus an optional Max for Live bridge (`bridges/ableton-m4l/`):

| Crate / Path | Safety | Responsibility |
|---|---|---|
| `crates/push3-core` | `#![forbid(unsafe_code)]` | `DisplayTransport` / `MidiTransport` traits, threaded 60 fps `Push3Session` (`nusb` + `midir`) with keepalive & hotplug, `BGR565+XOR` wire codec, MIDI/SysEx/MPE (`MpeTracker`), `LedSurface` dirty-diff & custom RGB palette, `EncoderBank` ballistics |
| `crates/push3-ui` | `#![forbid(unsafe_code)]` | Headless CPU 2D renderer (`tiny-skia` + crisp 1:1 pixel bitmap typography + optional `fontdue` vector faces) and 8-column Push 3 widget toolkit |
| `crates/push3-ffi` | Isolated `unsafe` + `catch_unwind` | Stable C11/C++17 ABI (`staticlib` + `cdylib`) with `cbindgen`-generated `include/push3/push3.h` |
| `crates/push3-sim` | `#![forbid(unsafe_code)]` | Pure-Rust desktop Push 3 simulator (`winit` + `softbuffer`) for hardware-free development |
| `crates/push3-probe` | `#![forbid(unsafe_code)]` | CLI hardware diagnostic & verification lab (`info`, `display`, `ui-demo`, `sharpness`, `hw-verify`, `mpe-sweep`, `hotplug`, `midi`, `led-test`, `clear-leds`) |
| `bridges/ableton-m4l/` | *(M2)* | Generic Ableton Live Max for Live takeover bridge (`grab_control` + Live 13 `live.push` over Shared Memory + UDP IPC) |

### Summary of Accepted Architecture Decisions

| ID | Decision | Rationale |
|---|---|---|
| **AD-1** | **Host-agnostic repository (incl. M4L bridge)** | Keeps `libpush3` free of any downstream host/DAW coupling while locking `bridges/ableton-m4l/`'s IPC wire protocol atomically with `push3-core`'s `AbletonM4LBridgeTransport`. |
| **AD-2** | **Safe Rust core + thin C11 ABI (`push3.h`)** | Compile-time memory/concurrency safety (`#![forbid(unsafe_code)]` outside `push3-ffi`), universal adoption (Rust, C/C++, Python, Go, C#, Max), mandatory `catch_unwind` at every `extern "C"` entry point, and `x86_64-pc-windows-gnu` MinGW compatibility. |
| **AD-3** | **Native OS USB via `nusb` (Zero `libusb`, Zero Zadig)** | Pure Rust (`MIT OR Apache-2.0`) calling native WinUSB / IOKit / usbdevfs directly — avoids LGPL-2.1 `libusb`, requires zero external USB DLLs, and coexists safely with Ableton Live's official signed Windows driver. MIDI uses `midir` (`MIT`) behind `MidiTransport`. |
| **AD-4** | **Headless CPU 2D renderer (`tiny-skia` + 1:1 pixel font)** | Renders `960×160` in < 1 ms on a dedicated background thread (works even when a host/VST GUI window is closed), zero GPU/OpenGL or runtime-JIT (`PROT_EXEC`) issues on macOS Hardened Runtime, and bit-deterministic for golden-image PNG tests. |
| **AD-5** | **Dual transports (`DirectUsbMidi` + `AbletonM4LBridge`)** | Never kills Ableton's display daemon or hijacks USB handles. Uses direct USB/MIDI when Push 3 is free, and switches cleanly to LOM `grab_control` + Live 13 `live.push` when hosted inside Ableton Live. |
| **AD-6** | **Local-first SDD + TDD + Simulator (No CI)** | Sub-2-second local `just check` gate (`fmt`, `clippy -D warnings`, unit/fixture/proptest/golden tests, `cargo deny check licenses`, C11/C++17 header compile check) plus on-demand `push3-probe` HIL tests. |

---

## 2. Core Library & UI Requirements (`REQ-LIB-*`)

### 2.1 Discovery, Hotplug & Lifecycle (`push3-core`)

- **`REQ-LIB-001` (Push 3 Controller Discovery):** Detect Push 3 Controller hardware (`VID 0x2982`, `PID 0x1969`) via `nusb` and its MIDI Live Port via `midir`.
- **`REQ-LIB-002` (Zero-Zadig Windows Compatibility):** Bind directly to Ableton's official signed WinUSB display interface (`MI_00`) without driver replacement.
- **`REQ-LIB-003` (Graceful Contention Handling):** Return typed `Push3Error::DeviceBusy` / `PUSH3_ERR_DEVICE_BUSY` when another app (e.g., Ableton Live) holds exclusive access — never panic, hang, or terminate external processes.
- **`REQ-LIB-004` (Automatic Hotplug & Reconnection):** Detect USB unplug/replug, emit connection state transitions (`Disconnected`, `Connecting`, `Connected`, `Busy`), and automatically re-sync LEDs, MPE mode, and display streaming upon reconnect.

### 2.2 Display Framebuffer & Streaming (`push3-core`)

- **`REQ-LIB-010` (Native Resolution & Formats):** Accept `960 × 160` source frames in `RGBA8888`, `BGRA8888`, or pre-packed `BGR565`.
- **`REQ-LIB-011` (Wire Encoding):** Pack frames into discrete 16-byte `FF CC AA 88` sync header + `160 × 2048`-byte stride (`327,680` B) `BGR565` payload masked with repeating `0xE7, 0xF3, 0xE7, 0xFF`.
- **`REQ-LIB-012` (Non-Blocking 60 fps Pacing & Keepalive):** Dedicated display thread paces frames up to 60 fps and resends keepalive frames within `< 1000 ms` when idle so the LCD never blanks.
- **`REQ-LIB-013` (Bounded Non-Blocking Frame Submission):** Frame submission completes without blocking callers on USB I/O.
- **`REQ-LIB-014` (Display Brightness):** Control LCD backlight (`0..=255`) via Push 3 SysEx `0x08`.

### 2.3 Controls, MPE, Encoders & LEDs (`push3-core`)

- **`REQ-LIB-020` (Typed Event Model):** Decode raw MIDI/SysEx into exhaustive `Push3Event` variants: `PadPress` / `PadRelease`, `PadMpeExpression` (X/Y/Z), `EncoderTurn` / `EncoderTouch` (`0..=10`), `JogWheel` (rotate, press, tilt left/right), `Button` (all 71 `Push3Button` variants), `Touchstrip`, and `Pedal`.
- **`REQ-LIB-021` (MPE & Non-MPE Switching):** Support runtime switching across `Mpe` (`1E 02`), `PolyAftertouch` (`1E 01`), and `ChannelAftertouch` (`1E 00`), plus `MpeBendMode` (`Off` / `Vertical` / `Horizontal` via `26 07 08 <mode> 00`, ±48 st = `170.67` raw steps/pad) and pre-`NoteOn` `CC 74` latching in `MpeTracker`.
- **`REQ-LIB-022` (RGB LEDs, Custom Palette & Dirty Diffing):** Maintain shadow LED buffers for 64 pads, illuminated buttons, and touchstrip; support custom 24-bit RGB palette uploads (`0x03` + `0x05`) and hardware animations (`Solid`, `Pulse*`, `Blink*`); transmit only changed LEDs.
- **`REQ-LIB-023` (Touchstrip Modes):** Support pitch-bend (center-return), unipolar mod-wheel, and host-controlled LED bar modes.
- **`REQ-LIB-024` (Encoder Ballistics):** Provide `EncoderBank` with configurable sensitivity presets (`Coarse` / `Medium` / `Fine` / `Custom`), `Shift` 10× fine precision, optional velocity acceleration, and stepped detent accumulation.

### 2.4 Pluggable Transports & C11 ABI (`push3-core`, `push3-ffi`)

- **`REQ-LIB-030` (Pluggable Transports):** All hardware I/O sits behind `DisplayTransport` and `MidiTransport` traits (`DirectUsbMidiTransport`, `SimulatorHandle`, and M2 `AbletonM4LBridgeTransport`).
- **`REQ-LIB-040` (Auto-Generated C11/C++17 ABI):** Expose opaque handles (`Push3Device*`), explicit `Push3Status` codes, and `cbindgen`-generated `include/push3/push3.h`.
- **`REQ-LIB-041` (Panic-Free FFI Boundary):** Wrap every `extern "C"` entry point in `std::panic::catch_unwind`, converting panics into `PUSH3_ERR_INTERNAL`.

### 2.5 Headless 2D UI Engine (`push3-ui`)

- **`REQ-LIB-050` (Headless CPU 2D Rendering):** Render `960 × 160` RGBA8888 frames purely on CPU via `tiny-skia` + crisp 1:1 pixel bitmap typography (`FontFace::Pixel` / `PixelBold`, plus optional `fontdue` faces) with zero GPU/window/JIT dependencies.
- **`REQ-LIB-051` (8-Column Push 3 Widgets):** Provide 120 px column-aligned primitives: `ColumnHeaderBar`, `ColumnFooterBar`, `RotaryDialWidget`, `ScrollableListWidget`, `StepSequencerView`, `WaveformScopeWidget`, and `ToastOverlayWidget`.
- **`REQ-LIB-052` (Deterministic Rendering):** Produce bit-identical RGBA8888 frames for identical inputs, enabling automated golden-image PNG regression tests.

### 2.6 Performance & Safety Budgets

| Metric | Target Budget |
|---|---|
| `push3-ui` `960×160` rasterization | `< 2.0 ms` p99 (target `< 0.8 ms`) |
| `RGBA8888` → `BGR565 + XOR` wire encode | `< 0.3 ms` p99 |
| End-to-end MIDI event latency | `< 1.5 ms` |
| Sustained Direct USB display rate | `60 fps` steady, zero blocking on caller threads |
| Safety & license purity | `#![forbid(unsafe_code)]` outside `push3-ffi`; `cargo deny check licenses` clean |

---

## 3. Ableton Live Max for Live Bridge (`REQ-M4L-*`, Milestone M2)

When a `libpush3`-powered plugin runs inside **Ableton Live**, Live exclusively owns the Push 3 USB display and WinMM MIDI port. `bridges/ableton-m4l/` (`Push3-Bridge.amxd` + lightweight Apache-2.0 Shared-Memory Jitter receiver external) lets any `libpush3` client take over Push 3 cleanly with **100% Ableton Live stability**:

```mermaid
sequenceDiagram
    participant Push3 as Ableton Push 3 HW
    participant Live as Ableton Live (LOM + live.push)
    participant M4L as Push3-Bridge.amxd
    participant IPC as Local IPC (Shm + UDP 127.0.0.1)
    participant Client as Any libpush3 Consumer

    M4L->>Live: LOM grab_control + live.push display=1 (Live 13+)
    M4L->>IPC: SessionActive(bridgeId)
    IPC->>Client: Switch to AbletonM4LBridgeTransport
    loop Active Takeover
        Push3->>Live: Pads / Encoders / Buttons (MPE routes natively via Live track)
        Live->>M4L: Grabbed control events
        M4L->>IPC: Binary Push3Event packet (UDP)
        IPC->>Client: Push3Event
        Client->>IPC: 960x160 RGBA8888 (SharedMem) + LED diffs (UDP)
        IPC->>M4L: Frame ready + LED updates
        M4L->>Live: jit.matrix 4 char 960 160 -> live.push & send_value
    end
    Note over Live,M4L: Track switch / Session / Disable
    M4L->>Live: LOM release_control + live.push display=0
```

### Requirements & IPC Wire Summary

- **`REQ-M4L-001..003` (Safe Takeover & Multi-Instance Focus):** Use official LOM `grab_control` / `release_control` only; always release cleanly on track switch, Session/Mix press, device disable, or set close; support up to 16 independent `bridgeId` tracks in one Live Set.
- **`REQ-M4L-010..011` (Display Streaming & Fallback):** Stream double-buffered `960×160` RGBA8888 frames via OS Shared Memory (`push3_bridge_fb_<id>`) into Live 13's `live.push` (`[jit.matrix 4 char 960 160]`); gracefully fall back to standard M4L `live.dial` parameter banks on Live 11/12.
- **`REQ-M4L-020..022` (MPE Pass-Through & Event/LED UDP):** Let Ableton Live natively route MPE MIDI to the track during MPE Play mode; forward grabbed control events and dirty-LED diffs over `127.0.0.1` UDP (`< 1 ms` latency, 2 Hz heartbeat). Verify Jog Wheel LOM exposure in M2 and provide automatic fallback bindings (`Master` encoder / arrows) if unexposed.

---

## 4. Local-First Verification Plan & Traceability

`libpush3` uses a **5-layer local test pyramid** (no CI required) gated by a single command (`just check`):

1. **Layer 1 — Unit, Hardware-Fixture Replay & FFI (`cargo test`):** Tests `BGR565+XOR` framing, replays real Push 3 M0/M1 captures from `tests/fixtures/` (2,442+ events covering all 71 buttons, Jog Wheel, encoders, touchstrip, ±48 st MPE glide), checks FFI null/panic safety, and compiles `include/push3/push3.h` under `gcc -std=c11 -Werror` and `g++ -std=c++17 -Werror`.
2. **Layer 2 — Property-Based Protocol Fuzzing (`proptest`):** Stress-tests MIDI, SysEx, `BGR565`, and encoder decoders against malformed/truncated inputs.
3. **Layer 3 — Headless Golden-Image PNG Tests (`push3-ui`):** Verifies deterministic `960×160` rendering against `tests/golden/` (`UPDATE_GOLDEN=1 cargo test -p push3-ui` refreshes baselines intentionally).
4. **Layer 4 — Transport Contract Tests (`SimulatorHandle`):** Exercises full `Push3Session` threading, keepalive, LED diffing, and fault-injected disconnect recovery without hardware.
5. **Layer 5 — Hardware-in-the-Loop (`push3-probe` / `just hil`):** On-demand local verification against physical Push 3 hardware (`info`, `display`, `sharpness`, `hw-verify`, `mpe-sweep`, `hotplug`, `ui-demo`).

### Requirements Traceability Matrix

| Requirement Group | Verification Layers | Milestone | Status |
|---|---|---|---|
| `REQ-LIB-001..004` (Discovery, WinUSB via `nusb`, Hotplug) | Layer 4 + Layer 5 (`info`, `hotplug`) | M0 / M1 | **Verified** |
| `REQ-LIB-010..014` (Framebuffer, BGR565+XOR, 60 fps, Brightness) | Layer 1 + Layer 4 + Layer 5 (`display`, `hw-verify`) | M0 / M1 | **Verified** |
| `REQ-LIB-020..024` (Events, MPE, LEDs, Palette, Encoders) | Layer 1 (Fixtures) + Layer 2 (`proptest`) + Layer 5 (`mpe-sweep`) | M0 / M1 | **Verified** |
| `REQ-LIB-030, 040, 041` (Traits, C11 ABI, `catch_unwind`) | Layer 1 (FFI + `gcc`/`g++`) + Layer 4 | M1 | **Verified** |
| `REQ-LIB-050..052` (`tiny-skia` + 1:1 pixel CPU UI) | Layer 1 + Layer 3 (Golden PNG) + Layer 5 (`sharpness`, `ui-demo`) | M1 | **Verified** |
| `REQ-M4L-001..022` (Ableton Live M4L Takeover Bridge) | Layer 2 (`proptest`) + Layer 4 + Live HIL | M2 | *Planned* |
