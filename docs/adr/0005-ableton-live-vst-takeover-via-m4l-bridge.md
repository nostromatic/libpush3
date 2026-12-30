# ADR-0005: Ableton Live VST Takeover via Max for Live Bridge

- **Status:** Accepted
- **Date:** 2026-12-30

## Context

When **VCV Rack 2 Pro** runs as a VST/AU plugin inside **Ableton Live**, Ableton Live's native Push 3 control surface and display daemon already hold exclusive OS handles to the Push 3 USB display endpoint (`WinUSB` on Windows, `IOKit` on macOS) and (on Windows WinMM) the Push 3 Live MIDI Port.

Attempting to kill Ableton's display process or forcibly hijack USB handles destabilizes Live, breaks across Live updates, and violates user trust. Meanwhile, commercially proven Max for Live instruments such as **Iftah's Sting 2** and **Fors Dyad** achieve seamless, rock-solid Push 3 takeover inside Live via Ableton's official Live Object Model (`grab_control` / `release_control`), and **Ableton Live 13** officially introduced the **`live.push`** Custom Device Display API accepting `[jit.matrix 4 char 960 160]`.

## Decision

Support **two complementary first-class hardware transports** behind `libpush3`'s `DisplayTransport` / `MidiTransport` Rust traits:
1. **`DirectUsbMidiTransport` (Milestones M1–M3):** Used whenever Push 3 is not claimed by Ableton Live (VCV Rack Free/Pro Standalone, Reaper/Bitwig/Cubase/FL VST, or Ableton Live with Push Control Surface disabled). Provides direct 60 fps native USB display (`nusb`) + full MIDI/MPE/SysEx/Jog Wheel access (`midir`).
2. **`AbletonM4LBridgeTransport` (Milestone M4 — Windows & macOS VST-in-Live):** Paired with a lightweight companion Max for Live device (`Push3-VCV-Bridge.amxd` + tiny Apache-2.0 Shared-Memory Jitter receiver external):
   - Uses LOM `grab_control` / `release_control` for pads, LEDs, encoders, and buttons.
   - Uses Live 13's official **`live.push`** (`jit.matrix 4 char 960 160`) fed via zero-copy OS Shared Memory for full 960×160 screen takeover (gracefully degrading to standard M4L parameter banks on Live 11/12).
   - Lets Ableton Live natively pass Push 3 MPE MIDI straight into the VCV Rack Pro VST track during MPE Play mode.
   - Instantly releases Push 3 back to Ableton Live whenever the user switches tracks or presses Session/Mix.

## Alternatives Considered

- **Force-kill `Push2DisplayProcess` / USB hijack:** Rejected—crashes Live, breaks on updates, fails OS exclusivity cleanly, unacceptable stability risk.
- **Custom Python Ableton Live Remote Script replacing Push3 script:** Fragile across Ableton Live point releases (Ableton frequently refactors internal Python control surface scripts) and harder for users to install/maintain than dropping a `.amxd` device on a track.
- **User Mode MIDI-only inside Live:** Leaves the Push 3 screen dead/generic and sacrifices RGB layout integration.

## Consequences

- **Positive:** 100% Ableton Live compatibility, stability, and instant track-focus switching across multiple VCV Rack Pro VST instances in a single Live Set—while keeping zero Ableton dependency when running VCV Standalone or in other DAWs!
- **Trade-off:** Requires Ableton Live Suite (or Standard + Max for Live) for the VST-in-Live bridge, and Live 13+ for full custom 960×160 pixel streaming inside Live; M4L display refresh is paced by Live's `live.push` frame-fetch scheduler.
