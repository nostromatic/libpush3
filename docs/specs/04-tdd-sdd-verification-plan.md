# SPEC-04: Local-First TDD, SDD & Verification Plan (Rust + Thin C++ Shell)

> **Status:** Draft v0.2 (Local-Only Workflow — No CI Pipeline)  
> **Methodology:** Spec-Driven Development (SDD) + Test-Driven Development (TDD) + Golden-Image Visual Verification + Hardware-in-the-Loop (HIL).

---

## 1. SDD + TDD Local Workflow Rules

Every unit of work follows a strict 5-step local loop:
1. **Specify:** Ensure a numbered requirement (`REQ-LIB-xxx`, `REQ-VCV-xxx`, `REQ-M4L-xxx`) exists and acceptance criteria are unambiguous.
2. **Red (Write Failing Tests First):** Add Rust tests (`#[test]`, `proptest!`, or golden-image tests) naming the `REQ-*` ID in the test module/doc comment (e.g., `/// Verifies REQ-LIB-011`).
3. **Green (Minimal Clean Implementation):** Implement only the clean, decoupled Rust (or thin C++ glue) needed to satisfy the spec and make `cargo test` pass.
4. **Refactor & Audit Locally:** Run `just check` (`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `cargo deny check licenses`).
5. **Hardware Verify (When Touching Drivers/Protocol):** Run `cargo test -- --ignored` (`#[ignore = "hil"]`) against the physical Push 3 Controller.

---

## 2. Five-Layer Local Test Pyramid

### Layer 1 — Pure Unit & Protocol Tests (`cargo test`, runs in ~1 s, No Hardware)
- **Display Wire Codec (`push3-core`):** Pixel packing (`RGBA8888` → `BGR565`), 2048-byte row stride padding, 16-byte header generation, and 4-byte XOR mask (`0xE7, 0xF3, 0xE7, 0xFF`) verified byte-for-byte against fixture vectors.
- **MIDI / SysEx / MPE Codec (`push3-core`):** Encoding/decoding all Push 3 SysEx commands, MPE voice/channel-to-pad `(row, col)` routing, 14-bit pitch bend scaling, relative 2's-complement encoder deltas, jog wheel events, and LED dirty-diffing.
- **Sequencer, Matrix & MPE Voice Allocator (`vcv-push3-engine`):** Sample-accurate step advancing, polyrhythmic clock divisions, probability determinism (seeded RNG), ratchets, micro-timing bounds, p-lock recall/release, voice stealing (oldest/quietest/retrigger), and `serde_json` schema migration round-trips.
- **VCV Patch Browser & Macro Bank Engine (`vcv-push3-engine`):** Tested 100% in pure Rust via mocked patch snapshots—module sorting, paging, fine-mode scaling, range clamping, deletion resilience, and undo gesture batching *without* launching VCV Rack.
- **FFI Boundary Contract (`push3-ffi`):** C11 header compilation check + `catch_unwind` panic-safety tests verifying zero unwinds across `extern "C"`.

### Layer 2 — Property-Based Protocol Fuzzing (`proptest`, runs locally inside `cargo test`)
- Generates thousands of arbitrary, truncated, oversized, corrupted, and out-of-order SysEx, MIDI, and M4L UDP/SharedMemory IPC byte slices—guaranteeing zero panics, zero OOB panics, and clean `Result::Err` recovery.

### Layer 3 — Headless Golden-Image Display Regression Tests (`push3-ui` + `png`)
- Renders every `push3-ui` widget and every VCV Rack screen view (Module Browser, Macro Bank, MPE Scale Setup, Sequencer Grid, Scope, Toast) into `960 × 160` RGBA8888 via `tiny-skia` + `fontdue`.
- Compares output pixel-for-pixel against committed golden PNGs in `tests/golden/`.
- On mismatch, writes a visual diff PNG to `target/golden-diffs/` for immediate local inspection (`UPDATE_GOLDEN=1 cargo test` refreshes baselines intentionally).

### Layer 4 — Transport Contract, Concurrency & Benchmark Tests (`SimulatorTransport` + `criterion`)
- Runs identical contract suites against `SimulatorTransport` (and local loopback IPC for `AbletonM4LBridgeTransport`):
  - Hotplug connect → disconnect → reconnect state recovery
  - 60 fps frame pacing & keepalive watchdog verification
  - Multi-instance Focus Arbitration handoff
  - Multi-threaded `rtrb` stress tests slamming lock-free queues between simulated audio, MIDI, and 60 fps display threads
- `cargo bench` (`criterion`) validates frame render (< 2.0 ms) and BGR565+XOR encode (< 0.3 ms) budgets.

### Layer 5 — Hardware-in-the-Loop (`#[ignore = "hil"]`, Local Workstation with Push 3)
- Executed explicitly via `cargo test -- --ignored` or `push3-probe --verify`:
  - `nusb` WinUSB enumeration without Zadig while confirming Ableton's official driver stays intact
  - 60 fps 10-minute USB bulk soak test (0 stalls, 0 memory growth)
  - Visual color-bar & checkerboard test (confirms `BGR565` channel order & stride on physical LCD)
  - Interactive pad/MPE/jog-wheel/encoder/LED hardware verification checklist

---

## 3. Requirements Traceability Matrix

| Requirement Group | Spec Reference | Primary Test Layer | Milestone |
|---|---|---|---|
| `REQ-LIB-001..004` (Discovery, WinUSB via `nusb`, Hotplug) | SPEC-01 §2.1 | Layer 4 (Sim) + Layer 5 (`hil`) | M0 / M1 |
| `REQ-LIB-010..014` (Framebuffer, BGR565+XOR, 60 fps) | SPEC-01 §2.2 | Layer 1 + Layer 4 (`criterion`) + Layer 5 | M0 / M1 |
| `REQ-LIB-020..023` (Events, MPE, LEDs, Touchstrip) | SPEC-01 §2.3 | Layer 1 + Layer 2 (`proptest`) + Layer 5 | M0 / M1 |
| `REQ-LIB-030, 040, 041` (Traits, C11 ABI, `catch_unwind`) | SPEC-01 §2.4–2.5 | Layer 1 (FFI tests) + Layer 4 | M1 |
| `REQ-LIB-050..052` (`tiny-skia` + `fontdue` CPU UI) | SPEC-01 §3 | Layer 3 (Golden-Image PNG) | M1 |
| `REQ-VCV-001..004` (Core Hub, Headless VST, Focus) | SPEC-02 §2.1 | Layer 1 + Layer 4 | M2 |
| `REQ-VCV-010..012` (Patch Browser, Macro Banks, Scope) | SPEC-02 §2.2 | Layer 1 + Layer 3 (Golden) | M2 |
| `REQ-VCV-020..032` (Clock, Buttons, MPE & Layouts) | SPEC-02 §2.3–3 | Layer 1 + Layer 5 (`hil`) | M2 |
| `REQ-VCV-040..051` (`Push3 Seq` & `Push3 Matrix`) | SPEC-02 §4–5 | Layer 1 (Sample-Accurate DSP) + Layer 3 | M3 |
| `REQ-VCV-060..061` (`rtrb` RT safety, `serde` JSON migration) | SPEC-02 §6 | Layer 1 + Layer 4 | M2 / M3 |
| `REQ-M4L-001..022` (Live 13 `live.push` + LOM Bridge) | SPEC-03 §2–3 | Layer 2 (`proptest`) + Layer 4 + Live HIL | M4 |

---

## 4. Local Quality Gates (No CI — Single `just check` Command)

Before committing or tagging any milestone locally, run:
1. **Formatting & Static Lint:** `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
2. **Unit, Fuzz & Golden Tests:** `cargo test --workspace` (100% pass rate; target **85%+ line coverage** checked locally via `cargo llvm-cov`).
3. **License Purity Gate:** `cargo deny check licenses` (verifies zero GPL/LGPL crates entered `Cargo.lock`).
4. **VCV Rack MinGW Link & Load Smoke Test (MSYS2 MinGW-w64):**
   - `cargo build --release --target x86_64-pc-windows-gnu`
   - `make && make install` → launch VCV Rack 2 locally and verify clean plugin load/unload.
5. **Hardware Soak Gate (Before Milestone Tag):** `cargo test -- --ignored` with physical Push 3 Controller attached.
