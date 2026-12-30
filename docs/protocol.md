# Ableton Push 3 Controller Protocol Reference

> **Hardware Verified On:** Ableton Push 3 **Controller Mode** (tethered USB-C, Serial `37908333`, Firmware `v1.0 build 91`, Windows 11 native `WinUSB`)  
> **Scope:** Push 3 Controller Mode only. Push 2 (`PID 0x1967`) and Push 3 Standalone Linux OS internals are out of scope.  
> **Capture Fixtures:** All findings below are locked into permanent replay tests under `tests/fixtures/` (`m0-*.json*`, `m1-mpe-glide-capture.jsonl`).

---

## 1. USB Device & Composite Interfaces

| Property | Verified Value |
|---|---|
| **Vendor ID (VID)** | `0x2982` (Ableton AG) |
| **Product ID (PID)** | `0x1969` (Push 3 Controller) |
| **Composite Parent (Windows)** | `usbccgp` |
| **`MI_00` (`Interface 0`, Alt `0`)** | `Ableton Push 3 Display` — native `WINUSB`, Bulk OUT `0x01` (`max_packet=512`), Bulk IN `0x81` |
| **`MI_01..03`** | Audio interfaces |
| **`MI_04..05`** | MIDI interfaces (`Ableton Push 3 MIDI`, `MIDIIN2`/`MIDIOUT2`, `MIDIIN3`/`MIDIOUT3`) |
| **`MI_06`** | `xPort` |

### OS Driver & Coexistence Rules

- **Windows (`WinUSB` — Zero Zadig):** Ableton Live installs a signed WinUSB INF for `MI_00`. `libpush3` accesses it directly via pure-Rust `nusb` (`SetupAPI` + `winusb.dll`). **Never replace the driver with Zadig** — doing so breaks Ableton Live's Push display integration.
- **Process Exclusivity:** USB display interfaces (`WinUSB` / `IOKit` / `usbdevfs`) and Windows WinMM MIDI ports are single-client exclusive. When Ableton Live owns Push 3, Direct USB/MIDI returns `Push3Error::DeviceBusy`; use the M2 Max for Live bridge (`docs/spec.md#3-ableton-live-max-for-live-bridge-m2`) to coexist with Live cleanly.

---

## 2. 960×160 Display Wire Protocol

Verified live at **~58.8–60 fps** via `nusb` on `MI_00` Bulk OUT `0x01`:

| Parameter | Verified Specification |
|---|---|
| **Physical Resolution** | `960 × 160` pixels (1:1 physical pixel mapping, verified via 1 px line & checkerboard tests) |
| **Pixel Format** | 16-bit little-endian **`BGR565`** (`bits [15:11]=B`, `[10:5]=G`, `[4:0]=R`) |
| **Row Stride** | `2048` bytes/row (`960 × 2 = 1920` pixel bytes + `128` zero padding bytes) |
| **Payload Size** | `160 × 2048 = 327,680` bytes (`640 × 512`-byte USB bulk packets) |
| **Frame Header** | **Discrete 16-byte USB bulk short packet:** `FF CC AA 88 00 00 00 00 00 00 00 00 00 00 00 00` |
| **XOR Mask** | Repeating 4-byte mask `0xE7, 0xF3, 0xE7, 0xFF` (`0xFFE7F3E7` LE) applied across the `327,680`-byte payload |
| **Keepalive Timeout** | Hardware reverts to *"Connect Push to a computer..."* ~2 s after frames stop; keepalive resend `< 1000 ms` prevents blanking |

> **Critical Framing Rule:** The 16-byte `FF CC AA 88` header **must** be submitted as its own discrete USB bulk OUT transfer *before* the 327,680-byte payload. Coalescing header + payload into a single buffer causes Push 3 to silently ignore the frame.

### Display Typography Finding

Because Push 3 renders at native 1:1 `BGR565`, small unhinted anti-aliased vector text (`11–13 px`) appears soft on the LCD. `push3-ui` therefore uses a **1:1 hard-pixel bitmap font** (`FontFace::Pixel` / `PixelBold`) by default for razor-sharp labels, while keeping smooth `tiny-skia` anti-aliasing for vector dials, arcs, waveforms, and rounded shapes.

---

## 3. MIDI Ports, Heartbeat & SysEx

### Ports

- **Live Port (`Ableton Push 3 MIDI`):** Full hardware control (64 pads, 71 buttons, Jog Wheel, 10 encoders, touchstrip, RGB LEDs, SysEx, MPE). Emits Active Sensing (`0xFE`) every ~270 ms.
- **User Port (`MIDIIN2` / `MIDIOUT2`):** Generic class-compliant MIDI mode.
- **External Port (`MIDIIN3` / `MIDIOUT3`):** Pass-through to physical MIDI / USB-A host port.

### Device Identity & SysEx Envelope

- **Envelope:** `F0 00 21 1D 01 01 <CmdID> <Payload...> F7` (`00 21 1D` = Ableton Manufacturer ID)
- **Universal Device Inquiry Reply (Captured):**  
  `F0 7E 01 06 02 00 21 1D 69 32 03 00 01 00 5B 00 6D 5E 09 12 00 03 01 14 04 F7` (`Model=3`, `Firmware=1.0 build 91`)

### Verified SysEx Commands

| Command | Bytes (`F0 00 21 1D 01 01 ... F7`) | Notes |
|---|---|---|
| **Set MIDI Mode** | `0A <mode>` | `00` = Live, `01` = User, `02` = Dual |
| **Set Expression / MPE Mode** | `1E <mode>` | `00` = Channel AT, `01` = Poly AT, `02` = **Push 3 Native MPE** |
| **Per-Pad Pitch Bend Axis** | `26 07 08 <axis> 00` | `00` = Off, `01` = Vertical (Y-axis bend), `02` = **Horizontal** (cross-pad X glide) |
| **Set LED Brightness** | `06 <val>` | `0..=127` (verified smooth dimming `127 → 7 → 127`) |
| **Set Display Brightness** | `08 <lsb> <msb>` | 8-bit `0..=255` split into 7-bit LSB/MSB (verified `255 → 15 → 255`) |
| **Set RGB Palette Entry** | `03 <idx> <r_lo> <r_hi> <g_lo> <g_hi> <b_lo> <b_hi>` | Custom 24-bit RGB into palette slots `0..=127` |
| **Reapply Palette** | `05` | Commits modified `0x03` palette entries to active LEDs |

---

## 4. Controls, MPE & LEDs (100% Hardware Verified)

### 8×8 MPE Pad Grid

- **Note Range:** `36..=99` (`row 0 = bottom`, `col 0 = left` → `note = 36 + row * 8 + col`).
- **Native MPE Mode (`1E 02` + `26 07 08 02 00`):**
  - Push 3 dynamically allocates member channels `2..=16` per active pad.
  - **X-Axis (Pitch Bend):** 14-bit Pitch Bend (`0..=16383`, center `8192`). Full-scale range is **±48 semitones** (`170.67` raw steps = **1.00 semitone = 1 pad**; e.g., 2 pads left = `raw 7851` = `-2.00 st`). Horizontal cross-pad glides stay locked to **1 MPE channel** without retriggering neighbor pads.
  - **Y-Axis (Slide):** `CC 74` (`0..=127`), often emitted immediately *before* `NoteOn` — consumers must latch pre-`NoteOn` `CC 74` per channel (`MpeTracker` handles this automatically). Sliding vertically across rows releases the source pad and triggers the adjacent row's pad.
  - **Z-Axis (Pressure):** Channel Pressure (`0..=127`).
  - **Release:** `NoteOff` carries release velocity (`0..=127`).

### Jog Wheel, Encoders & Touchstrip

| Control | Touch Message | Movement / Action Message |
|---|---|---|
| **Jog Wheel** | `Note 11` | Rotate `CC 70` (signed 7-bit `+1`/`-1`), Tilt Left `CC 93`, Click/Press `CC 94`, Tilt Right `CC 95` |
| **Encoders 1–8** | `Note 0..=7` | Rotate `CC 71..=78` (relative 2's-complement 7-bit) |
| **Master Encoder** | `Note 8` | Rotate `CC 79` |
| **Tempo Encoder** | `Note 10` | Rotate `CC 14` |
| **Touchstrip** | `Note 12` | Position: Ch 1 14-bit `PitchBend` (`0..=16383`, auto-centers to `8192`) |

### Physical Buttons & LEDs

- All **71 physical Push 3 buttons** are verified in `tests/fixtures/m0-push3-buttons-verified.json` and mapped in `push3_core::Push3Button`.
- Key Push 3 button CCs (distinct from Push 2): `CC 32` (`Add`), `CC 33` (`Swap`), `CC 34` (`SessionOverview`), `CC 35` (`Convert`), `CC 43..=36` (Scene buttons top-to-bottom), `CC 65` (`Capture`), `CC 80` (`Sets`), `CC 81` (`Learn`), `CC 82` (`Save`), `CC 83` (`Lock`), `CC 91` (`Session D-Pad Center`), `CC 92` (`New`).
- **LED Addressing:** Pad LEDs use `NoteOn` (`36..=99`, velocity = palette index `0..=127`); button LEDs use `CC` (value = palette index). MIDI channel `0` = Solid; channels `1..=15` select hardware-timed `Pulse` / `Blink` animations (verified on Push 3 pads).

---

## 5. Key Prior-Art References

| Project | Relevance |
|---|---|
| [`Ableton/push-interface`](https://github.com/Ableton/push-interface) | Official Push 2 display framing, XOR mask, SysEx envelope, and LED palette baseline |
| [`danielknng/push3-protocol-docs`](https://github.com/danielknng/push3-protocol-docs) | Community Push 3 MIDI/SysEx/MPE delta documentation |
| [`git-moss/DrivenByMoss`](https://github.com/git-moss/DrivenByMoss) | Battle-tested Push 3 MPE SysEx (`1E 02`, `26 07 08 02 00`) & `PID 0x1969` reference |
| [`ffont/push2-python`](https://github.com/ffont/push2-python) | Ergonomic API & desktop simulator pattern (inspiration for `push3-sim`) |
| **Iftah Sting 2 / Fors Dyad / Live 13 `live.push`** | Proven Max for Live LOM `grab_control` + `[jit.matrix 4 char 960 160]` screen takeover inside Ableton Live |
