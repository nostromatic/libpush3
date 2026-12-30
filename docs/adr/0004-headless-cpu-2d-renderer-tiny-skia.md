# ADR-0004: Headless CPU 2D Renderer (`tiny-skia` + `fontdue`) over NanoVG & Blend2D

- **Status:** Accepted
- **Date:** 2026-12-30

## Context

The Push 3 display is a `960 × 160` (153,600 pixel) color LCD driven at up to 60 fps. Three constraints dictate our renderer choice:
1. **VCV Rack VST Closed-Window Trap:** When VCV Rack 2 Pro runs as a VST/AU/CLAP and the plugin GUI window is closed, Rack stops calling `ModuleWidget::draw()` and pauses/tears down its OpenGL/NanoVG context. Any screen renderer coupled to Rack's NanoVG freezes the Push 3 hardware LCD whenever the VST window is closed.
2. **macOS Hardened Runtime / Ableton Live Compatibility (Phase 2):** Notarized macOS DAWs (including Ableton Live on Apple Silicon) run under Hardened Runtime without arbitrary `allow-jit` entitlements for third-party plugins. Renderers relying on runtime JIT (`mmap(PROT_EXEC)`) risk crashing inside hosted plugins.
3. **Pure Rust, Apache-2.0 Compatible, Deterministic Local Testing:** `push3-ui` must render headlessly in `cargo test` for deterministic golden-image PNG regression testing with zero GPU/window-system dependency.

## Decision

Adopt **`tiny-skia`** (**BSD-3-Clause**) + **`fontdue`** (**MIT OR Apache-2.0 OR Zlib**) + optional **`resvg`** (**MIT OR Apache-2.0**) inside `push3-ui`, executing on a dedicated background 60 fps Rust render thread decoupled from VCV Rack's OpenGL GUI thread.

## Alternatives Considered

- **VCV Rack NanoVG / OpenGL `FramebufferWidget`:** Rejected—freezes when VST window closes, cannot run headlessly in `cargo test`, and couples `libpush3` to OpenGL/VCV Rack.
- **Blend2D (C++ JIT):** Rejected—requires C++ bridge + AsmJit runtime JIT (`PROT_EXEC` risk on macOS Ableton Live) and is overkill for 153,600 pixels.
- **`embedded-graphics` alone (as in `mbracher/push2_display`):** Great for embedded targets, but lacks anti-aliased vector paths, smooth rotary arcs, alpha compositing, gradients, and crisp anti-aliased TrueType typography expected on a Push 3 studio display.
- **`cosmic-text` (Apache-2.0):** Excellent full text-shaping engine; slightly heavier than needed for Latin parameter labels/numbers today, though trivially swappable later inside `push3-ui` if international/RTL text shaping is ever desired.

## Consequences

- **Positive:** 100% pure safe Rust, ~200 KiB footprint, < 1 ms CPU render time for 960×160, silky 60 fps Push 3 display even with closed VST windows, zero macOS JIT/Hardened Runtime issues, and bit-deterministic RGBA8888 output for golden-image `cargo test` diffs.
- **Trade-off:** We build our own focused 8-column Push 3 widget primitives on top of `tiny-skia`—which is actually ideal for matching Push 3's exact 8 × 120 px hardware encoder geometry.
