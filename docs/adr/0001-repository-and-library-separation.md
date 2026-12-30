# ADR-0001: Two-Repository Scheme (`libpush3` incl. Ableton M4L Bridge + `vcv-push3`)

- **Status:** Accepted
- **Date:** 2026-12-30
- **Deciders:** Project Maintainer & Architecture Team

## Context

The project encompasses three logical layers:
1. A standalone, reusable Ableton Push 3 Controller library (`push3-core`, `push3-ui`, `push3-ffi`, `push3-probe`, `push3-sim`).
2. An optional Ableton Live Max for Live takeover bridge (`grab_control` + Live 13 `live.push` over Shared Memory + UDP IPC) that knows nothing about VCV Rack and speaks `libpush3`'s generic transport protocol.
3. A VCV Rack 2 plugin (`Push3 Core` Hub + `Push3 MPE`, `Push3 Seq`, `Push3 Matrix` Expanders).

We must avoid over-fragmenting into 4+ repositories (especially during solo local-first development without CI) while still keeping `libpush3` completely free of VCV Rack coupling and preserving VCV Rack's single-plugin expander ABI safety.

## Decision

Adopt **Option B — Two Independent Apache-2.0 Repositories** (checked out side-by-side locally under `ableton_push/`):
1. **`libpush3`** — Reusable, Rack-agnostic Rust Cargo workspace (`push3-core`, `push3-ui`, `push3-ffi`, `push3-probe`, `push3-sim`) **plus** `bridges/ableton-m4l/` (at Milestone M4).
   - Keeping `bridges/ableton-m4l/` inside `libpush3` keeps the Shared Memory / UDP IPC wire protocol locked atomically with `push3-core`'s `AbletonM4LBridgeTransport` and lets *any* `libpush3` consumer (not just VCV Rack) get Ableton Live VST takeover for free.
2. **`vcv-push3`** — **Single** VCV Rack 2 plugin repository containing `vcv-push3-engine` (Rust `staticlib`) + thin C++ shells for **`Push3 Core` and all Expanders (`Push3 MPE`, `Push3 Seq`, `Push3 Matrix`)** in one `plugin.json` / `.vcvplugin` binary.
   - Keeping Core + Expanders in one VCV plugin prevents raw in-memory expander struct ABI skew and avoids duplicating `libpush3` linkage across multiple DLLs.
3. **Scope strictly to Push 3 Controller Mode (`VID 0x2982`, `PID 0x1969`)** under **Apache License 2.0**.

## Alternatives Considered

- **4+ repositories (splitting VCV Core vs Expanders + separate M4L repo):** Rejected—breaks VCV Rack expander ABI safety, forces duplicate static linkage, and creates heavy local version-sync overhead.
- **Putting M4L bridge inside `vcv-push3`:** Rejected—unnecessarily couples a generic Push 3 Ableton Live takeover bridge to VCV Rack and risks IPC wire-format drift against `push3-core`.
- **Single monorepo:** Rejected—external developers adopting `libpush3` shouldn't have to clone VCV Rack panels, `plugin.mk`, and Rack SDK scaffolding.

## Consequences

- **Positive:** Razor-clean open-source separation (`libpush3` has zero VCV dependencies), atomic IPC protocol maintenance for the Ableton Live bridge, single-install VCV plugin with safe expander communication, and instant local cross-repo iteration via Cargo path overrides (`../libpush3`).
- **Trade-off:** `libpush3` will host a small `bridges/ableton-m4l/` folder alongside Rust crates at M4 (completely ignored by `cargo build`).
