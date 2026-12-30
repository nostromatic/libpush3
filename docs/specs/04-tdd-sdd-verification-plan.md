# SPEC-04: Local-First TDD, SDD & Verification Plan (`libpush3`)

> **Status:** Active v0.3 (Local-Only Workflow — No CI Pipeline)  
> **Scope:** `libpush3` workspace (`push3-core`, `push3-ui`, `push3-ffi`, `push3-sim`, `push3-probe`) and `bridges/ableton-m4l/`.  
> **Methodology:** Spec-Driven Development (SDD) + Test-Driven Development (TDD) + Golden-Image Visual Verification + Hardware-in-the-Loop (HIL).

---

## 1. SDD + TDD Local Workflow Rules

Every unit of work follows a strict 5-step local loop:
1. **Specify:** Ensure a numbered requirement (`REQ-LIB-xxx` or `REQ-M4L-xxx`) exists and acceptance criteria are unambiguous.
2. **Red (Write Failing Tests First):** Add Rust tests (`#[test]`, `proptest!`, fixture replays, or golden-image PNG tests) naming the `REQ-*` ID.
3. **Green (Minimal Clean Implementation):** Implement only the clean, decoupled Rust needed to satisfy the spec and make `cargo test` pass.
4. **Refactor & Audit Locally:** Run `just check` (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test --workspace --doc`, `cargo deny check licenses`).
5. **Hardware Verify (When Touching Drivers/Protocol):** Run `push3-probe` (`sharpness`, `hw-verify`, `mpe-sweep`, `hotplug`, `ui-demo`) or `just hil` against physical Ableton Push 3 Controller hardware.

---

## 2. Five-Layer Local Test Pyramid

### Layer 1 — Pure Unit, Fixture Replay & FFI Tests (`cargo test`, < 1 s, No Hardware)
- **Display Wire Codec (`push3-core`):** Pixel packing (`RGBA8888` → `BGR565`), 2048-byte row stride padding, discrete 16-byte `FF CC AA 88` sync header, and 4-byte XOR mask (`0xE7, 0xF3, 0xE7, 0xFF`).
- **MIDI / SysEx / MPE / Encoder Codec (`push3-core`):** Real Push 3 Controller hardware captures replayed from `tests/fixtures/` (`m0-push3-capture.jsonl`, `m0-mpe-capture.jsonl`, `m0-push3-buttons-verified.json`, `m1-mpe-glide-capture.jsonl`), verifying all 71 buttons, Jog Wheel, 10 encoders, touchstrip, `MpeTracker` pre-`NoteOn` `CC 74` latching, ±48 semitone horizontal glide scaling, LED dirty-diffing, and `EncoderBank` ballistics.
- **FFI Boundary Contract (`push3-ffi`):** Null-pointer safety, simulator round-trip over C ABI, `catch_unwind` panic guards, plus `gcc -std=c11 -Wall -Wextra -Werror` and `g++ -std=c++17 -Wall -Wextra -Werror` verification on `include/push3/push3.h`.

### Layer 2 — Property-Based Protocol Fuzzing (`proptest`, runs inside `cargo test`)
- Generates arbitrary, truncated, oversized, and malformed MIDI, `SysEx`, `BGR565`, and encoder input streams — guaranteeing zero panics and clean `Result::Err` / clamping behavior.

### Layer 3 — Headless Golden-Image Display Regression Tests (`push3-ui` + `png`)
- Renders every core `push3-ui` showcase screen (`ParameterBank`, `ModuleBrowser`, `SequencerScope`, `ToastOverlay`) into `960 × 160` RGBA8888 using `tiny-skia` + crisp 1:1 pixel typography (`pixel_font`).
- Verifies bit-identical determinism across repeated renders and pixel-for-pixel equality against committed baselines in `tests/golden/` (`UPDATE_GOLDEN=1 cargo test -p push3-ui` intentionally refreshes baselines).

### Layer 4 — Transport Contract Tests (`SimulatorHandle`)
- Runs `Push3Session` end-to-end against `SimulatorHandle` (exercising the real `BGR565 + XOR` wire encoder/decoder, 60 fps display thread, keepalive watchdog, LED dirty-diff flushing, synthetic event injection, and fault-injected disconnect handling).

### Layer 5 — Hardware-in-the-Loop (Local Workstation with Physical Push 3)
- Verified via `push3-probe` subcommands:
  - `info` — native WinUSB / `nusb` + `midir` enumeration (zero Zadig)
  - `display` / `sharpness` — 60 fps 1:1 physical `960×160` LCD & typography check
  - `hw-verify` — LCD backlight (`0x08`), LED brightness (`0x06`), hardware Pulse/Blink animations, custom 24-bit RGB palette (`0x03` + `0x05`)
  - `mpe-sweep` — `0x26` MPE bend axis & live X/Y/Z tracking
  - `hotplug` — USB-C unplug/replug recovery & Ableton Live `DeviceBusy` detection

---

## 3. Requirements Traceability Matrix (`libpush3`)

| Requirement Group | Spec Reference | Primary Test Layer | `libpush3` Milestone | Status |
|---|---|---|---|---|
| `REQ-LIB-001..004` (Discovery, WinUSB via `nusb`, Hotplug) | SPEC-01 §2.1 | Layer 4 (Sim) + Layer 5 (`hotplug`) | M0 / M1 | Verified |
| `REQ-LIB-010..014` (Framebuffer, BGR565+XOR, 60 fps, Brightness) | SPEC-01 §2.2 | Layer 1 + Layer 4 + Layer 5 (`display`, `hw-verify`) | M0 / M1 | Verified |
| `REQ-LIB-020..023` (Events, MPE, LEDs, Custom RGB, Encoders) | SPEC-01 §2.3 | Layer 1 (Fixtures) + Layer 2 (`proptest`) + Layer 5 | M0 / M1 | Verified |
| `REQ-LIB-030, 040, 041` (Traits, C11 ABI, `catch_unwind`) | SPEC-01 §2.4–2.5 | Layer 1 (FFI + `gcc`/`g++`) + Layer 4 | M1 | Verified |
| `REQ-LIB-050..052` (`tiny-skia` + 1:1 pixel CPU UI) | SPEC-01 §3 | Layer 1 + Layer 3 (Golden-Image PNG) | M1 | Verified |
| `REQ-M4L-001..022` (Live 13 `live.push` + LOM Takeover Bridge) | SPEC-03 §2–3 | Layer 2 (`proptest`) + Layer 4 + Live HIL | M2 | Planned |

---

## 4. Local Quality Gates (No CI — Single `just check` Command)

Before committing or tagging any `libpush3` milestone locally, run:
1. **Formatting & Static Lint:** `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
2. **Unit, Fixture, Fuzz, Golden & Doc Tests:** `cargo test --workspace && cargo test --workspace --doc`.
3. **License Purity Gate:** `cargo deny check licenses` (verifies zero GPL/LGPL crates in `Cargo.lock`).
4. **C11 / C++17 Header Gate:** Regenerate `include/push3/push3.h` via `just headers` and compile-check with `gcc -std=c11 -Wall -Wextra -Werror` & `g++ -std=c++17 -Wall -Wextra -Werror`.
5. **Hardware Check (Before Milestone Tag):** Verify `push3-probe` (`ui-demo`, `hw-verify`, `hotplug`) on physical Push 3 Controller hardware.
