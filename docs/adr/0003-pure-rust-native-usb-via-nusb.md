# ADR-0003: Pure-Rust Native OS USB Transport (`nusb`) over `libusb`

- **Status:** Accepted
- **Date:** 2026-12-30

## Context

Most existing Push 2/3 display projects (`Ableton/push2-display-with-juce`, `push2-python`, `ed9m_vcv`, `push-tethered-app`, `mbracher/push2_display`) depend on `libusb-1.0` (directly or via `rusb`). Adopting `libusb` creates two major drawbacks:
1. **LGPL-2.1 License Friction:** `libusb` is LGPL-2.1-or-later, conflicting with our pure Apache-2.0 static-linking goal and imposing relinking obligations on downstream consumers.
2. **External C Build & DLL Friction on Windows/MinGW:** Bundling or compiling C `libusb` across MSVC and MSYS2 MinGW-w64 adds brittle build steps, while Zadig tutorials routinely break Ableton Live's signed WinUSB display driver.

## Decision

1. **USB Display Transport — Adopt [`nusb`](https://github.com/kevinmehall/nusb) (`MIT OR Apache-2.0`):**
   - Pure Rust, **zero `libusb`**, directly invoking native OS USB APIs (**WinUSB** on Windows, **IOKit** on macOS, **usbdevfs** on Linux).
   - Compiles cleanly on `x86_64-pc-windows-gnu` (MinGW) and `x86_64-pc-windows-msvc` with zero external DLLs.
   - Binds directly to Ableton's already-installed official signed Windows WinUSB display interface (**zero Zadig**, never breaks Ableton Live).
   - Use modern `nusb` (with composite-device `WinUsb_GetAssociatedInterface` support) and verify exact Push 3 interface index + Bulk OUT `0x01` in Milestone M0 (`push3-probe`).
2. **MIDI / MPE / SysEx Transport — Adopt [`midir`](https://github.com/Boddlnagg/midir) (`MIT`) behind our `MidiTransport` trait:**
   - Uses **WinMM** (`-lwinmm`) by default on Windows MinGW for rock-solid compatibility, with optional `winrt` / `winmidi2` (Windows MIDI Services) feature flags for future Windows 11 multi-client MIDI, **CoreMIDI** on macOS, and **ALSA** on Linux.

## Alternatives Considered

- **`rusb` (Rust wrapper around C `libusb`):** Rejected due to LGPL-2.1 licensing and C cross-compilation friction under MinGW.
- **Hand-written raw `windows-sys` WinUSB + `IOKit` + `usbdevfs`:** Rejected because `nusb` already implements, tests, and maintains this exact pure-Rust native OS architecture under MIT/Apache-2.0.

## Consequences

- **Positive:** 100% pure Apache-2.0/MIT dependency tree (`cargo deny` verified), zero external USB DLLs, zero Zadig driver damage on Windows, and ~1,000 lines of unsafe OS USB boilerplate avoided.
- **Mitigation:** Validate composite USB interface claiming on physical Push 3 hardware as the very first Milestone M0 deliverable (`push3-probe`).
