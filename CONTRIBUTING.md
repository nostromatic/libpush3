# Contributing Guide (`libpush3`)

`libpush3` follows **Spec-Driven Development (SDD)**, **Architecture Decision Records (ADRs)**, and **local-first Test-Driven Development (TDD)** in pure safe **Rust** (with an isolated, panic-safe C11 FFI facade in `push3-ffi`).

## Engineering Principles

1. **Spec First (SDD):** Every new feature or protocol capability must trace to a numbered requirement (`REQ-LIB-xxx` or `REQ-M4L-xxx`) in [docs/spec.md](docs/spec.md). Update the spec before changing behavior.
2. **Record Big Decisions:** Any significant architectural, crate, protocol, or ABI trade-off must be recorded in the Architecture Decisions section of [docs/spec.md](docs/spec.md) before implementation.
3. **Test First (TDD — Local Workflow):**
   - Write failing unit, property (`proptest`), hardware-fixture replay, or golden-image PNG tests *before* writing implementation code.
   - Keep pure logic (display wire codecs, MIDI/SysEx/MPE decoders, LED diffing, encoder ballistics, UI layout rendering) 100% decoupled from OS drivers via `DisplayTransport` / `MidiTransport` so `cargo test` runs in seconds without hardware.
   - Hardware-dependent tests must be marked `#[ignore = "hil"]` (Hardware-in-the-Loop) and executed explicitly with `just hil` when a Push 3 is connected.
4. **Zero-LGPL / Apache-2.0 Purity:** Every crate and asset must be Apache-2.0 compatible (Apache-2.0, MIT, BSD-2/3, Zlib, ISC, OFL-1.1). Run `cargo deny check licenses` locally before committing dependency changes.
5. **Strict Safety & Panic-Free FFI:**
   - Workspace enforces `#![forbid(unsafe_code)]` everywhere except `crates/push3-ffi`.
   - Every `extern "C"` entry point in `push3-ffi` **must** wrap execution in `std::panic::catch_unwind` and return a typed `Push3Status` — never unwind a Rust panic across the C ABI.
   - Regenerate `include/push3/push3.h` via `just headers` whenever `push3-ffi` exports change, and verify C11/C++17 header compilation.

## Development Environment Setup

- **Windows:** Follow the CLI-first [Windows Development Setup Guide](docs/dev-setup-windows.md) (MSYS2 `MINGW64` + Rust `stable-x86_64-pc-windows-gnu`). Do **not** install Zadig.

## Local Pre-Commit Quality Checklist (No CI)

Run `just check` locally before committing:

```bash
just check
# Equivalent to:
#   cargo fmt --all -- --check
#   cargo clippy --workspace --all-targets -- -D warnings
#   cargo test --workspace
#   cargo test --workspace --doc
#   cargo deny check licenses
```

## Commit Conventions

- Use **Conventional Commits**: `feat(core): ...`, `feat(ui): ...`, `feat(ffi): ...`, `fix(usb): ...`, `docs(adr): ...`, `chore(deps): ...`.
- Reference requirement IDs in commit bodies (e.g., `Implements REQ-LIB-012, REQ-LIB-022`).

## License

By contributing, you agree that your contributions will be licensed under the **Apache License, Version 2.0**.
