# ADR-0007: Local-First TDD, SDD, Golden-Image Testing & Hardware Simulator Strategy

- **Status:** Accepted
- **Date:** 2026-12-30

## Context

Hardware controller integrations and audio plugins notoriously suffer from regressions, untestable UI/driver coupling, and slow edit-test feedback loops. We are committing to **Spec-Driven Development (SDD)** and **deeply tested local-first Test-Driven Development (TDD)** in Rust—building and verifying everything **locally** (no CI infrastructure for now).

## Decision

1. **Spec-First Traceability:** Every capability is defined by a numbered requirement (`REQ-LIB-xxx`, `REQ-VCV-xxx`, `REQ-M4L-xxx`) in `docs/specs/` and referenced directly in Rust test doc comments/module names.
2. **Strict Pure-Logic Decoupling:**
   - Protocol codecs (BGR565+XOR, SysEx, MPE, LED diffing), `push3-ui` widgets, and VCV core engines (`PatchBrowser`, `MacroBank`, `MpeAllocator`, `SeqEngine`, `MatrixEngine`) are written in `#![forbid(unsafe_code)]` Rust with **zero OS driver calls and zero VCV Rack GUI dependencies**, communicating strictly through Rust traits (`DisplayTransport`, `MidiTransport`).
3. **Five-Layer Local Verification Pyramid (Zero CI Required):**
   - **Unit & Integration (`cargo test`):** Runs in ~1–2 s locally.
   - **Property-Based Protocol Fuzzing (`proptest`):** Stress-tests MIDI/SysEx/MPE/IPC decoders locally on every `cargo test` run.
   - **Headless Golden-Image PNG Regression Tests (`tiny-skia` + `png`):** Renders every 960×160 screen view and diffs against committed golden PNGs in `tests/golden/`.
   - **`SimulatorTransport` & `push3-sim` (`winit` + `softbuffer`):** Pure-Rust desktop Push 3 simulator + contract test double so UI and sequencer layouts can be developed and tested even when Push 3 isn't plugged in.
   - **Hardware-in-the-Loop (`#[ignore = "hil"]` + `push3-probe`):** Run locally on demand via `cargo test -- --ignored` against the physical Push 3 Controller.
4. **Single-Command Local Quality Gate (`just check`):**
   - Runs `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, and `cargo deny check licenses` locally (plus `cargo llvm-cov` and `cargo bench` when profiling coverage/performance).

## Alternatives Considered

- **GitHub Actions CI from day 0:** Deferred per maintainer preference to keep iteration fast, local-first, and zero-overhead while building M0–M2; can be added trivially later by invoking the exact same `just check` commands.
- **Manual hardware-only testing:** Rejected—slow feedback loop and high regression risk in complex sequencer, MPE, and display logic.

## Consequences

- **Positive:** Sub-2-second local TDD feedback loop, compile-time memory/concurrency guarantees without needing external sanitizer CI farms, automated visual regression catches, and effortless local Apache-2.0 license enforcement.
- **Trade-off:** Discipline rests on running `just check` locally before commits (optionally wired to a local `.git/hooks/pre-commit` script).
