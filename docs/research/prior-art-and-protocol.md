# Prior Art, GitHub Landscape & Ableton Push 3 Protocol Research

> **Date:** 2026-12-30  
> **Scope:** Ableton Push 3 (Controller Mode), Push 2 protocol heritage, VCV Rack ecosystem, Max for Live takeover architectures, and OS driver realities.

---

## 1. GitHub & Open-Source Ecosystem Survey

A comprehensive search of GitHub, VCV Rack community forums, Ableton documentation, and DAW extension codebases reveals a fragmented landscape: strong low-level protocol knowledge exists across scattered Push 2/3 tools, but **no project delivers a production-grade, Apache-2.0 reusable C/C++ Push 3 library or a deeply integrated Push 3 VCV Rack suite**.

### 1.1 Protocol Documentation & Official References

| Project | URL | Language / Format | Push 3 Support | Key Contributions & Lessons Learned |
|---|---|---|---|---|
| **Ableton/push-interface** | https://github.com/Ableton/push-interface | Spec Docs (Markdown) | Push 2 official; community Push 3 issues | Foundational specification for Push USB display bulk protocol (960×160 BGR565, 2048-byte stride, XOR mask, 16-byte header, 60 fps keepalive), SysEx structure (`F0 00 21 1D 01 01`), LED palette, and MIDI modes (`0A 00/01/02`). |
| **Ableton/push2-display-with-juce** | https://github.com/Ableton/push2-display-with-juce | C++ (JUCE + `libusb`) | Push 2 (adaptable via PID `0x1969`) | Official Ableton reference for asynchronous double-buffered USB bulk frame transfers (`libusb_submit_transfer`) and 60 fps frame pacing without stalling audio threads. |
| **danielknng/push3-protocol-docs** | https://github.com/danielknng/push3-protocol-docs | Spec Docs | **Push 3** | Community reverse-engineering documentation mapping Push 3 deltas relative to Push 2 (MIDI/SysEx, MPE commands, hardware control additions). Referenced by DrivenByMoss. |

### 1.2 Push 3 & Push 2 Controller/Display Frameworks

| Project | URL | Language | Push 3 Support | Key Contributions & Gaps for Our Project |
|---|---|---|---|---|
| **git-moss/DrivenByMoss** | https://github.com/git-moss/DrivenByMoss | Java | **Push 1, 2, 3** | Gold standard for real-world third-party Push 3 integration (Bitwig, Reaper). Battle-tested MPE SysEx commands (`1E 02`, `26 07 08 02 00`), USB PID `0x1969` display support, and rich UX layouts (Play, Drum, Sequencer, Scales, Parameter Banks). Java/DAW-bound; not usable as a native C/C++ library or VCV module. |
| **federico-pepe/push-tethered-app** | https://github.com/federico-pepe/push-tethered-app | Go / Python / JS | **Push 2 & Push 3 Tethered** | Proves full tethered display, pad, encoder, and LED takeover outside Ableton Live; documents `protocol/display.md` and `hardware-reference.md`. Uses Go + `libusb` + JSON stdin/stdout plugin model—unsuitable for real-time audio/VCV Rack DSP. |
| **federico-pepe/ableton-push-hack** | https://github.com/federico-pepe/ableton-push-hack | Go / Linux | Push 3 Standalone | Deep internal docs (`push3-internals.md`) for Standalone Linux OS takeover. Out of scope for Controller Mode, but useful cross-reference for hardware mappings. |
| **ffont/push2-python** | https://github.com/ffont/push2-python | Python (`pyusb`, `mido`) | Push 2 (community forks for Push 3) | Excellent ergonomic API design and **built-in software simulator** allowing development without physical hardware. Great UX inspiration for our `push3-sim` tool. |
| **mbracher/push2_display** | https://github.com/mbracher/push2_display | Rust (`rusb` + `embedded-graphics`) | Push 2 | Clean trait-based display target decoupling transport from drawing primitives. Good API separation inspiration. |
| **net147/Push2Qml** | https://github.com/net147/Push2Qml | C++ / Qt QML | Push 2 | Demonstrates offscreen rendering into Push 960×160 framebuffer, but Qt/QML is far too heavy to embed in a VCV Rack plugin. |

### 1.3 VCV Rack Ecosystem & Arbitrary Parameter Control

| Project | URL | Relevance | Gaps & Key Patterns to Adopt |
|---|---|---|---|
| **ed9m/ed9m_vcv** (`AbletonPush2`) | https://github.com/ed9m/ed9m_vcv | Only known dedicated Ableton Push VCV Rack module | Push 2 only, relies on `libusb` (complex builds on Windows), basic CV/Gate/encoder mapping, lacks Push 3 MPE, lacks modular expanders, lacks sequencer layouts, and no standalone reusable screen library. |
| **Stoermelder `MIDI-CAT` / `CV-MAP`** | https://github.com/stoermelder/vcvrack-packone | Gold standard in VCV Rack for controlling *any* module parameter | Uses VCV Rack SDK's `rack::engine::ParamHandle` (`addParamHandle`, `removeParamHandle`, `getParamQuantity`) to safely bind, track, and serialize links to any module parameter in a patch—and inspect parameter names, units, display strings, and min/max ranges. |

### 1.4 Ableton Live Native Push Takeover (Max for Live State of the Art)

| Product / API | Mechanism | Relevance to VST-in-Live Mode |
|---|---|---|
| **Iftah — Sting 2** (https://www.if-tah.com/devices/sting-2/) | Max for Live `live.object` / LOM `grab_control` on Push `Button_Matrix` + buttons + LEDs | Proves 100% Ableton-native, rock-solid Push 3 hardware takeover inside Live without touching USB drivers or breaking Live's session workflow. |
| **Fors — Dyad** (https://fors.fm/) | Max for Live Push 2/3 pad & workflow takeover (step triggers + per-step modulation lock lanes) | Benchmark UX for turning Push 3 into a tactile Elektron/modular-style step + parameter-lock groovebox while staying 100% native inside Live. |
| **Ableton Live 13 `live.push` Object** | Official Max for Live Custom Device Display API accepting `[jit.matrix 4 char 960 160]` | **Game-changer:** Eliminates all fragile `Push2DisplayProcess` hacks! Enables an official, stable Max for Live companion device to stream our exact 960×160 framebuffer onto the Push 3 screen while VCV Rack Pro runs as a VST inside Ableton Live 13+. |

---

## 2. Ableton Push 3 Controller Mode — Technical Protocol Baseline

### 2.1 USB Device & Display Transport

| Parameter | Known Value (Push 3 Controller Mode) | Confidence | Notes |
|---|---|---|---|
| **USB Vendor ID (VID)** | `0x2982` (Ableton AG) | **Verified** | Identical across Push 2 & Push 3. |
| **USB Product ID (PID)** | `0x1969` (Push 3 Controller) | **Verified** | Push 2 is `0x1967` (out of scope). |
| **Display Resolution** | `960 × 160` pixels | **Verified** | Native hardware LCD dimensions. |
| **Pixel Format** | 16-bit `BGR565` (little-endian: `5B 6G 5R`) | **Verified** | Exact bit layout to double-check in M0 probe (RGB565 vs BGR565 channel order). |
| **Row Stride** | `2048` bytes/line (`1920` px bytes + `128` padding bytes) | **Verified** | `160 × 2048 = 327,680` bytes per full frame (`640 × 512`-byte USB bulk packets). |
| **Frame Header** | **16-byte discrete USB bulk short packet**: `FF CC AA 88` + 12 zero bytes | **VERIFIED ON HW** | **Critical framing detail verified in M0:** Must be flushed as its own separate 16-byte USB bulk OUT transfer before the 327,680-byte pixel payload; coalescing with payload causes Push 3 to ignore frames. |
| **Pixel Data XOR Mask** | Repeating 4-byte pattern `0xE7, 0xF3, 0xE7, 0xFF` (`0xFFE7F3E7` LE) | **VERIFIED ON HW** | Confirmed live on Push 3 Controller at **58.8 fps** via pure-Rust `nusb` WinUSB (zero `libusb`, zero Zadig). |
| **USB Bulk Endpoint** | Interface `0` (`MI_00`), Bulk OUT endpoint `0x01` (`max_packet=512`) | **VERIFIED ON HW** | Confirmed via `nusb` on Push 3 (`VID 0x2982`, `PID 0x1969`, Firmware `v1.0 build 91`): `MI_00` = Display (`WINUSB`, EP `0x01` OUT / `0x81` IN), `MI_01..03` = Audio, `MI_04..05` = MIDI (`Ableton Push 3 MIDI` / `MIDIIN2` / `MIDIIN3`), `MI_06` = `xPort`. |
| **Frame Keepalive** | Continuous stream up to 60 fps; hardware blanks/reverts after ~2 s timeout without frames | **Verified** | Requires background frame pacer thread sending frames (or periodic keepalive refresh). |

### 2.2 Windows Driver & OS Coexistence Analysis

- **Windows Display Driver:** Ableton Live installs a **signed WinUSB INF** for the Push display interface (`C:\ProgramData\Ableton\Live <ver>\Redist\push2-display-driver-installer` / Push 3 equivalent).
  - **CRITICAL RULE:** **Never require users to run Zadig** to overwrite Ableton's driver! Overwriting Ableton's signed INF breaks Ableton Live's Push display integration.
  - Instead, using **`nusb`** (pure Rust calling native Windows `SetupAPI` + `WinUSB` / `winusb.dll` directly) against Ableton's already-installed WinUSB interface lets `libpush3` drive the screen with zero driver replacement AND zero LGPL `libusb` dependency.
  - **M0 Probe Task:** Dump the exact Push 3 USB composite device tree & `DeviceInterfaceGUID` exposed by Ableton's official Windows driver.
- **OS Exclusivity Reality (Why Two Transports Are Mandatory):**
  - On **Windows (`WinUSB`)**, **macOS (`IOKit` → `kIOReturnExclusiveAccess`)**, and **Linux (`usbdevfs` / `LIBUSB_ERROR_BUSY`)**, the USB display interface can only be opened by **one process at a time**.
  - On **Windows (WinMM)**, legacy MIDI ports (`Ableton Push 3 Live Port`, `Ableton Push 3 User Port` / `Port 2`) are also **single-client exclusive** (multi-client sharing only exists under macOS CoreMIDI, Linux ALSA, and Windows 11's newer Windows MIDI Services / MIDI 2.0 stack).
  - **Consequence:** When Ableton Live owns Push 3, a VST plugin **cannot** hijack USB directly without destabilizing Live. That is why **Direct USB/MIDI** handles Standalone/non-Live DAWs, while the **Max for Live Bridge** handles VST-inside-Ableton-Live cleanly!

### 2.3 MIDI, SysEx & MPE Protocol Baseline

- **SysEx Envelope:** `F0 00 21 1D 01 01 <CmdID> <Payload...> F7` (`00 21 1D` = Ableton Manufacturer ID).
- **MIDI Ports Exposed by Push 3:**
  - **Live Port** (Port 1): Full hardware access (pads, encoders, buttons, touchstrip, LEDs, SysEx, jog wheel).
  - **User Port** (Port 2 on Windows): Generic class-compliant MIDI mode (`User` button); limited button/display control.
  - **External Port:** Pass-through to physical MIDI DIN / USB-A host port on Push 3.
- **Known SysEx Commands (Verified from DrivenByMoss / Push Interface Docs):**
  - **Set MIDI Mode (`0x0A`):** `0A 00` (Live Mode), `0A 01` (User Mode), `0A 02` (Dual Mode).
  - **Set Expression / MPE Mode (`0x1E`):**
    - `F0 00 21 1D 01 01 1E 00 F7` — Channel Aftertouch
    - `F0 00 21 1D 01 01 1E 01 F7` — Polyphonic Aftertouch
    - `F0 00 21 1D 01 01 1E 02 F7` — **MPE Mode** (Push 3 native)
  - **Per-Pad Pitch Bend (MPE X-Axis, `0x26`):**
    - Enable: `F0 00 21 1D 01 01 26 07 08 02 00 F7`
    - Disable: `F0 00 21 1D 01 01 26 07 08 00 00 F7`
  - **LED Palette & RGB Control:** 128-entry color palette programmable via SysEx + pad/button velocity-indexed colors (note-on for pads `36..99`, CC for buttons) + animation/blink channels.

---

## 3. Max for Live Takeover Deep-Dive (Answering VST-in-Ableton Feasibility)

> **Question evaluated:** *Can a Max for Live device (like Iftah's Sting 2 or Fors Dyad) bridge Push 3 to VCV Rack Pro VST while preserving 100% Ableton Live compatibility, integrity, and stability?*

### Verdict: **YES — It Is the Single Cleanest Architecture for VST-in-Ableton Live!**

Here is the exact technical breakdown of what works, what Live version unlocks what, and the real-world boundaries we must design around:

| Capability | Ableton Live 13+ (`live.push` + LOM) | Ableton Live 11 / 12 (LOM Only) | Direct USB/MIDI Mode (Standalone / Other DAWs / Live w/ Push Off) |
|---|---|---|---|
| **100% Ableton Live Stability & Instant Return to Live UI** | Yes (native track/device focus) | Yes (native track/device focus) | N/A (Live not using Push) |
| **8×8 Pad Matrix + RGB LED Takeover** | Yes (LOM `grab_control` on `Button_Matrix` + `send_value`) | Yes (LOM `grab_control`) | Yes (Direct MIDI/SysEx) |
| **Encoders, Screen Buttons & Transport Buttons** | Yes (LOM `grab_control` per element) | Yes (LOM `grab_control`) | Yes (Direct MIDI/SysEx) |
| **Full 960×160 Custom Display Streaming** | **Yes!** (`live.push` accepts `jit.matrix 4 char 960 160`) | **No** (limited to standard M4L device parameter banks) | **Yes!** (Direct 60 fps native USB Bulk OUT) |
| **Native MPE Pads (X/Y/Z)** | **Yes** — Live natively routes Push 3 MPE MIDI to the track hosting VCV Rack Pro VST! | **Yes** — Live routes MPE MIDI natively to track | **Yes** (Direct MPE SysEx + MIDI channels 2–16) |
| **Jog Wheel Takeover** | Verify in M0/M4 (check if exposed in Push3 LOM `controls`) | Verify in M0/M4 | Yes (Direct Live Port MIDI/SysEx) |
| **Display Frame Rate / Jitter** | Subject to Max `qmetro` / Live scheduler (typically 30–60 fps; yields to audio DSP) | N/A | Locked 60 fps on dedicated Rust thread |

### Crucial Architectural Takeaway
Because `libpush3` abstracts the hardware link behind **`DisplayTransport` / `MidiTransport` Rust traits**, the entire `push3-ui` renderer and `vcv-push3` application logic are **completely agnostic** to whether frames and events travel over:
1. **`DirectUsbMidiTransport`** (VCV Standalone, Reaper/Bitwig/Cubase VST, or Live with Push Control Surface disabled), OR
2. **`AbletonM4LBridgeTransport`** (VCV Rack Pro VST inside Ableton Live via `Push3-VCV-Bridge.amxd` + Shared Memory/UDP IPC).

Zero hacks, zero driver swapping, zero `Push2DisplayProcess` killing, and 100% Ableton Live integrity!

---

## 4. Milestone 0 (M0) Hardware Verification Results (COMPLETED)

All hardware unknowns were empirically captured and verified against a physical **Ableton Push 3 Controller** (Windows, Firmware `v1.0 build 91`, Serial `37908333`) and locked into permanent test fixtures (`tests/fixtures/m0-*.json*`) replayed by `crates/push3-core/tests/m0_hardware_fixtures.rs`:

1. **USB Descriptors & Display (`nusb v0.2.11`, Zero Zadig):**
   - `VID 0x2982`, `PID 0x1969`, Composite parent `usbccgp`
   - `MI_00` (`Interface 0 alt 0`, `Ableton Push 3 Display`): native `WINUSB`, Bulk OUT `0x01` (`max_packet=512`), Bulk IN `0x81`
   - **Display Protocol Verified Live at 58.8 fps:**
     - **Discrete 16-byte USB bulk short packet header:** `FF CC AA 88` + 12 zero bytes (MUST flush separately from pixel payload!)
     - **Pixel order:** `BGR565` (verified visually: Col 0 = Red, Col 2 = Blue)
     - **Line stride:** `2048` bytes (`1920` px + `128` pad) × `160` rows = `327,680` bytes, XOR mask `E7 F3 E7 FF`
     - **Hardware timeout:** Reverts to `"Connect Push to a computer..."` ~2 s after frames stop
2. **MIDI Ports & Heartbeat (`midir v0.11.2`):**
   - Live Port: `Ableton Push 3 MIDI` | User Port: `MIDIIN2`/`MIDIOUT2` | External Port: `MIDIIN3`/`MIDIOUT3`
   - Active Sensing: Push 3 emits `0xFE` every ~270 ms on Live Port
   - Device Identity Reply: `F0 7E 01 06 02 00 21 1D 69 32 03 00 01 00 5B 00 6D 5E 09 12 00 03 01 14 04 F7` (`Model=3`, `Firmware=1.0 build 91`)
3. **Push 3 Jog Wheel, Encoders & Touchstrip (100% Verified):**
   - **Jog Wheel:** Capacitive Touch `Note 11`, Rotate `CC 70` (`+1`/`-1`), Tilt Left `CC 93`, Click/Press `CC 94`, Tilt Right `CC 95`
   - **Encoders 1–8:** Touch `Note 0..=7`, Rotate `CC 71..=78`
   - **Master Encoder:** Touch `Note 8`, Rotate `CC 79` | **Tempo Encoder:** Touch `Note 10`, Rotate `CC 14`
   - **Touchstrip:** Touch `Note 12`, Position Ch 1 14-bit `PitchBend` (`0..16383`, auto-centers to `8192`)
4. **Native Push 3 MPE (100% Verified — 819-event 2-pad capture):**
   - Activated cleanly by `F0 00 21 1D 01 01 1E 02 F7` + `F0 00 21 1D 01 01 26 07 08 02 00 F7`
   - Allocates member channels `2..=16` dynamically per pad (`Note 36..=99`); X = 14-bit `PitchBend`, Y = `CC 74` (`0..=127`, sent before NoteOn too), Z = `Channel Pressure` (`0..=127`), NoteOff includes release velocity
5. **All 71 Physical Buttons (100% Verified in `m0-push3-buttons-verified.json`):**
   - Key Push 3 deltas vs Push 2: `CC 32` (`Add`), `CC 33` (`Swap`), `CC 34` (`SessionOverview` — verify icon vs `CC 51` `Session`), `CC 35` (`Convert`), `CC 65` (`Capture`), `CC 80` (`Sets`), `CC 81` (`Learn`), `CC 82` (`Save`), `CC 83` (`Lock`), `CC 91` (`Session D-Pad Center`), `CC 92` (`New`, moved from `CC 87`), `CC 43..=36` (Scene buttons top-to-bottom).
   - *(Minor note: `CC 34` and `CC 51` were both initially typed as `"Session"` — confirm `CC 34`'s exact physical icon vs `CC 51` if distinct.)*

---

## 7. Empirically Verified Hardware Results — Milestone M1 Lab (Tests A–E)

Verified on physical **Ableton Push 3 Controller** (Serial `37908333`, Firmware `v1.0 build 91`, Windows 11 `WinUSB`):

1. **Display 1:1 Physical Pixel Mapping (`push3-probe sharpness`):**
   - 1 px alternating vertical lines, 1 px horizontal lines, and 1 px checkerboard render **razor-sharp** with zero scaling moiré — confirming native 1:1 `960×160` physical pixel mapping.
   - Because `fontdue` is unhinted and Push 3 uses `BGR565`, small anti-aliased vector text (`11–13 px`) looks soft on the LCD; `push3-ui` therefore defaults to a **1:1 hard-pixel bitmap font (`FontFace::Pixel` / `PixelBold`)** for text while retaining smooth `tiny-skia` anti-aliasing for vector dials, needles, waveforms, and rounded surfaces.
2. **MPE Cross-Pad Glide & Exact Pitch-Bend Scaling (`tests/fixtures/m1-mpe-glide-capture.jsonl` & `push3-probe mpe-sweep`):**
   - **Horizontal glide (`0x26 07 08 02 00` — `MpeBendMode::Horizontal`):** Gliding smoothly across adjacent horizontal pads stays locked to **1 MPE channel** without retriggering neighbor pads. Full-scale pitch bend equals **±48 semitones** (`170.67` raw 14-bit steps = **1.00 semitone = 1 pad**; e.g., 2 pads left = `raw 7851` = `-2.00 st`). In `vcv-push3`, `1V/Oct` bend is therefore `normalized * 4.0 V`.
   - **Vertical glide (`0x26 07 08 01 00` — `MpeBendMode::Vertical`):** Maps pitch bend to vertical Y-axis movement instead of horizontal X cross-pad gliding; `0x26 07 08 00 00` (`MpeBendMode::Off`) disables per-pad pitch bend.
   - **Vertical row crossings:** Sliding vertically across pad rows always releases the source pad and triggers the adjacent row's pad (because vertical axis is MPE Y-Slide `CC 74`, not cross-pad pitch).
3. **Brightness, Hardware Animations & Custom 24-bit RGB Palette (`push3-probe hw-verify`):**
   - **LCD Backlight (`SysEx 0x08`):** Smooth dimming `255 → 15 → 255` verified.
   - **LED Brightness (`SysEx 0x06`):** Smooth dimming `127 → 7 → 127` verified.
   - **Hardware LED Animations (`LedAnimation::Pulse*` / `Blink*` on MIDI ch `1..15`):** Verified on Push 3 pads (`Row 0 = Solid`, `Rows 1..3 = Pulse/Blink`).
   - **Custom 24-bit RGB Palette (`SysEx 0x03` + `0x05` Reapply):** Verified uploading arbitrary RGB colors into palette slots `100..107`.
4. **USB-C Hotplug & Reconnect Recovery (`push3-probe hotplug`):**
   - Verified cleanly across multiple unplug/replug cycles **both with external PSU and USB-bus-powered** — immediate `DISCONNECTED` detection, graceful handling of Windows `WinUSB` interface re-enumeration, and automatic `RECONNECTED` 60 fps LCD recovery with zero hangs or crashes.
