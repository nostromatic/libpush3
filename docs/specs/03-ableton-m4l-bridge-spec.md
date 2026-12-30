# SPEC-03: Ableton Live Max for Live Takeover Bridge (`libpush3/bridges/ableton-m4l`)

> **Status:** Draft v0.2 (Target: Milestone M4 — Windows & macOS Ableton Live VST Compatibility)  
> **Home Repository:** `libpush3/bridges/ableton-m4l/` (generic to *any* `libpush3` consumer, with `vcv-push3` as flagship client)  
> **Inspiration:** Iftah *Sting 2*, Fors *Dyad*, and Ableton Live 13's official `live.push` Custom Device Display API.  
> **Goal:** Enable seamless Push 3 takeover when any `libpush3`-powered VST/AU (such as **VCV Rack 2 Pro** + `vcv-push3`) runs inside **Ableton Live**, preserving **100% Ableton Live integrity, stability, and zero driver/USB hacks**.

---

## 1. Architectural Rationale

When Ableton Live is running with Push 3 active, Live's native control surface and display service exclusively own:
- USB Bulk Display Endpoint (`0x2982:0x1969`, Interface `0`)
- Push 3 Live MIDI Port (especially exclusive under Windows WinMM)

Because the Max for Live bridge speaks `libpush3`'s generic hardware protocol (960×160 RGBA8888 framebuffer + `Push3Event` / LED diff packets) with **zero VCV Rack–specific coupling**, it lives inside `libpush3/bridges/ableton-m4l/` so its IPC wire protocol evolves atomically with `push3-core`'s `AbletonM4LBridgeTransport` and benefits *every* `libpush3` adopter.

```mermaid
sequenceDiagram
    participant Push3 as Ableton Push 3 HW
    participant Live as Ableton Live (Control Surface + Display)
    participant M4L as Push3-Bridge.amxd (LOM + live.push)
    participant IPC as Local IPC (SharedMem + UDP Loopback)
    participant Client as Any libpush3 Host / VCV Rack Pro VST

    Note over Live,M4L: User selects track with VST + enables Takeover
    M4L->>Live: LOM grab_control (Button_Matrix, Encoders, Buttons)
    M4L->>Live: live.push display=1 (Live 13+)
    M4L->>IPC: Heartbeat + SessionActive(bridgeId)
    IPC->>Client: Switch transport -> AbletonM4LBridgeTransport

    loop Interactive Control & 60fps Display
        Push3->>Live: Pad / Encoder / Button events
        Live->>M4L: Forward grabbed control events (MPE routes natively via Live Track MIDI!)
        M4L->>IPC: Event packet (UDP loopback)
        IPC->>Client: libpush3 Push3Event
        Client->>IPC: 960x160 RGBA8888 frame (Shared Memory) + LED diff packet (UDP)
        IPC->>M4L: Frame ready + LED updates
        M4L->>Live: jit.matrix 4 char 960 160 -> live.push & send_value (LEDs)
        Live->>Push3: Render Push 3 LCD & RGB LEDs natively
    end

    Note over Live,M4L: User switches to another Live track or presses Session/Mix
    M4L->>Live: LOM release_control + live.push display=0
    Live->>Push3: Instant, 100% clean return to Ableton Live UI!
```

---

## 2. Functional Requirements

### 2.1 Takeover & Graceful Release (100% Live Integrity)

- **`REQ-M4L-001` (Non-Invasive LOM Grab/Release):** `Push3-Bridge.amxd` shall acquire Push 3 controls strictly through Ableton's official Live Object Model (`control_surfaces` → `grab_control` / `release_control`).
- **`REQ-M4L-002` (Automatic Focus Follow & Safe Release):**
  - Takeover activates automatically when the host track/device is selected in Live (and Takeover is armed) or toggled via a dedicated Push button shortcut.
  - Switching tracks, entering Session/Mix view, disabling the M4L device, or closing the Live set **always** invokes `release_control` and sets `live.push` `display 0`, immediately restoring Push 3 to standard Live operation with zero stuck controls or ghost LEDs.
- **`REQ-M4L-003` (Multiple Client/VST Instances in One Live Set):** Each Live track hosting a `libpush3` client + `Push3-Bridge.amxd` carries a unique `bridgeId` (slot `1..16`). Selecting Track A focuses Client A on Push 3; selecting Track B instantly hands Push 3 to Client B.

### 2.2 Display Streaming (`live.push` on Live 13+ & Graceful Live 12 Fallback)

- **`REQ-M4L-010` (Live 13+ Full 960×160 Frame Streaming):** On Ableton Live 13+, `Push3-Bridge.amxd` shall receive `960 × 160` RGBA8888 frames via zero-copy OS Shared Memory (`CreateFileMapping` on Windows / `shm_open` on macOS), populate a `[jit.matrix 4 char 960 160]`, and feed it directly into Live's official `live.push` object on Live's frame-fetch outlet signal.
- **`REQ-M4L-011` (Ableton Live 11 / 12 Graceful Degradation):** On Ableton Live versions prior to `live.push`, the bridge shall detect the absence of `live.push` automatically, continue providing full pad/LED/encoder/button takeover via `grab_control`, and mirror the active 8 encoder parameter names & values to standard M4L `live.dial` bank controls.

### 2.3 MPE & Control Routing Inside Ableton Live

- **`REQ-M4L-020` (Native Live MPE Pass-Through):** When in `MPE Play` layout inside Ableton Live, the bridge shall allow Live's native MPE MIDI pipeline to route Push 3's full-resolution per-pad X/Y/Z expression directly into the host VST track, while grabbing pads only for Sequencer / Matrix / Drum layouts.
- **`REQ-M4L-021` (Control Event Forwarding):** Grabbed pad presses, encoders (including touch states), screen buttons, transport/mode buttons, and (where exposed by Push 3 LOM) jog wheel events shall serialize into compact binary UDP loopback packets (`127.0.0.1`) with `< 1 ms` localhost latency.
- **`REQ-M4L-022` (LED Diff Forwarding):** `push3-core` sends compact dirty-LED diff packets over UDP; `Push3-Bridge.amxd` applies them via LOM `send_value` to Push 3's `Button_Matrix` and grabbed buttons.

---

## 3. IPC Wire Protocol Summary

| Channel | Mechanism | Direction | Payload | Frequency |
|---|---|---|---|---|
| **Control Events** | Local UDP (`127.0.0.1`) | M4L → `push3-core` | Binary framed events (`magic`, `ver`, `bridgeId`, `seq`, `Push3Event[]`) | Event-driven (< 1 ms) |
| **LED & Mode Commands** | Local UDP (`127.0.0.1`) | `push3-core` → M4L | Binary framed LED diffs + grab mask (`MPE_PASSTHROUGH` vs `GRAB_GRID`) | Event-driven / ≤ 60 Hz |
| **Display Framebuffer** | OS Shared Memory (`push3_bridge_fb_<id>`) | `push3-core` → M4L | Double-buffered atomic header (`frameCounter`, `width=960`, `height=160`, `activeIdx`) + `2 × 614,400` B RGBA8888 | Driven by `live.push` fetch outlet (up to 60 fps) |
| **Heartbeat / Discovery** | Local UDP (`127.0.0.1`) | Bidirectional | `HELLO` / `HEARTBEAT` / `FOCUS_GAINED` / `FOCUS_LOST` | 2 Hz |

---

## 4. Known Constraints & M0/M4 Validation Items

1. **Shared-Memory Jitter External:** Passing raw `614,400` B RGBA8888 frames from OS Shared Memory into `jit.matrix` at 30–60 fps requires a tiny Apache-2.0 Max/Jitter external (`push3_shm_rx.mxe64` / `.mxo`, ~250 LOC) inside `bridges/ableton-m4l/`. (Push 3 Standalone does not support externals, which is explicitly out of scope since we target Push 3 **Controller Mode** on Windows/macOS.)
2. **Jog Wheel LOM Exposure:** Verify in M0/M4 whether Push 3's Live Control Surface exposes the Jog Wheel to M4L `grab_control`. If not exposed by Live's LOM, provide an automatic fallback binding (e.g., `Master` encoder or `Up/Down` arrows + `Select`) when running under `AbletonM4LBridgeTransport`.
