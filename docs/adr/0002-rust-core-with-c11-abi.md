# ADR-0002: Rust Core with Auto-Generated C11 ABI (`push3.h`) & Thin C++ VCV Shell

- **Status:** Accepted
- **Date:** 2026-12-30

## Context

Our system combines:
1. Low-level byte-level protocol codecs (USB bulk display packing, SysEx, MPE channel routing), multi-threaded real-time streaming, and complex state machines (Patch Browser, Multi-Track Sequencer, MPE Voice Allocator).
2. A reusable open-source library (`libpush3`) meant for broad adoption across Rust, C/C++, Python, Go, C#, and Max externals.
3. A VCV Rack 2 plugin (`vcv-push3`), whose host SDK requires C++ `rack::Module` / `ModuleWidget` / `ParamHandle` classes compiled via MSYS2 MinGW-w64 GCC on Windows.
4. Maintainer goal: learn Rust deeply while maximizing memory safety, compile-time concurrency guarantees, and fast local-only TDD without needing heavy C++ CI/sanitizer pipelines.

## Decision

1. **Write all core logic (~85–100%) in safe Rust (`#![forbid(unsafe_code)]` outside FFI):**
   - `libpush3` (`push3-core`, `push3-ui`, `push3-probe`, `push3-sim`) is 100% safe Rust.
   - `vcv-push3-engine` (Patch Browser, Macro Banks, MPE Voice Allocator, Sample-Accurate Sequencer, Matrix, Screen views) is 100% safe Rust compiled as a `staticlib`.
2. **Expose a tiny, isolated C11 ABI (`push3-ffi` & `vcv-push3-engine/src/ffi.rs`) generated via `cbindgen`:**
   - All FFI uses opaque pointers (`Push3Device*`), explicit status enums, and mandatory `std::panic::catch_unwind` wrappers so Rust panics never unwind across FFI into VCV Rack or a DAW.
3. **Keep VCV Rack C++ strictly as a thin (~15%) SDK shell (`src/modules/*.cpp`):**
   - On Windows, compile Rust targeting **`x86_64-pc-windows-gnu`** so the resulting `.a` archive links seamlessly with VCV Rack's MSYS2 MinGW-w64 `plugin.mk` (`-lbcrypt -ladvapi32 -luserenv -lws2_32 -lntdll -lwinmm`).

## Alternatives Considered

- **Pure C++20 throughout:** Eliminates the thin Rust↔C++ FFI boundary and makes official VCV Library automated C++ builds simpler, *but* forfeits Rust's compile-time memory/concurrency safety, loses `nusb` (forcing ~1,000 LOC of hand-written unsafe WinUSB/IOKit/usbdevfs C++ glue), and creates slower/heavier local TDD & dependency management (CMake + Catch2 + ASan/TSan).
- **Pure Rust without C++ shell:** Not possible for VCV Rack 2 plugins, which require C++ ABI classes inheriting from `rack::engine::Module` and `rack::app::ModuleWidget`.

## Consequences

- **Positive:** Compile-time elimination of UB, buffer overflows, and data races; effortless `cargo test` + `proptest` + `cargo deny` local workflow; forces razor-sharp separation between pure engine logic and Rack GUI boilerplate; first-class Rust crate *and* universal C11 ABI consumer support.
- **Trade-off:** Requires installing `rustup target add x86_64-pc-windows-gnu` on Windows for VCV Rack builds, and distribution of `.vcvplugin` binaries via GitHub Releases / local `make install` (since official VCV Library build servers don't provide `rustc` by default).
