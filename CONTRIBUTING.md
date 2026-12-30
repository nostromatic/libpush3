# Contributing Guide

This project follows **Spec-Driven Development (SDD)**, **Architecture Decision Records (ADRs)**, and **local-first Test-Driven Development (TDD)** in **Rust** (with a thin C++ shell for the VCV Rack 2 SDK boundary).

## Engineering Principles

1. **Spec First (SDD):** Every new feature or protocol capability must trace to a numbered requirement (`REQ-LIB-xxx`, `REQ-VCV-xxx`, `REQ-M4L-xxx`) in `docs/specs/`. Update specs before changing behavior.
2. **Record Big Decisions (ADR):** Any significant architectural, crate, protocol, or UX trade-off must be documented as an ADR in `docs/adr/` using MADR format before implementation.
3. **Test First (TDD — Local Workflow):**
   - Write failing unit, property (`proptest`), or golden-image PNG tests *before* writing implementation code.
   - Keep pure logic (protocol codecs, sequencer engine, MPE allocator, layout state machines, parameter formatters) 100% decoupled from OS drivers and VCV Rack GUI widgets so `cargo test` runs in seconds without hardware.
   - Hardware-dependent tests must be marked `#[ignore = "hil"]` (Hardware-in-the-Loop) and executed explicitly with `cargo test -- --ignored` when a Push 3 is connected.
4. **Zero-LGPL / Apache-2.0 Purity:** Every crate and C/C++ dependency must be Apache-2.0 compatible (Apache-2.0, MIT, BSD-2/3, Zlib, ISC, Public Domain). Run `cargo deny check licenses` locally before committing dependency changes.
5. **FFI & Real-Time Audio Safety:**
   - Minimize `unsafe`: isolate all FFI in dedicated `ffi` modules; keep 95%+ of Rust code `#![forbid(unsafe_code)]`.
   - Every `extern "C"` entry point **must** wrap logic in `std::panic::catch_unwind` and return a typed error status—never unwind a Rust panic across FFI into VCV Rack or a DAW.
   - Zero heap allocations, zero blocking syscalls, and zero mutex contention on VCV Rack's `Module::process()` audio thread (use lock-free `rtrb` SPSC ring buffers).

## Development Environment Setup

- **Windows:** Follow the CLI-first [Windows Development Setup Guide](docs/dev-setup-windows.md) (MSYS2 `MINGW64` + Rust `stable-x86_64-pc-windows-gnu`).

## Local Pre-Commit Quality Checklist (No CI)

Run these locally before committing:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check licenses
```

When modifying the VCV Rack C++ shell (inside MSYS2 MinGW-w64):

```bash
make clean && make && make install
```

## Commit Conventions

- Use **Conventional Commits**: `feat(core): ...`, `fix(usb): ...`, `docs(adr): ...`, `test(seq): ...`, `chore(deps): ...`.
- Reference requirement IDs in commit bodies (e.g., `Implements REQ-LIB-012, REQ-LIB-014`).

## License

By contributing, you agree that your contributions will be licensed under the **Apache License, Version 2.0**.
