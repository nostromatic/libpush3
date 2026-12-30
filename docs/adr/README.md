# Architecture Decision Records (`libpush3`)

| ID | Title | Status |
|---|---|---|
| [ADR-0001](0001-repository-and-library-separation.md) | Two-Repository Scheme (`libpush3` incl. Ableton M4L Bridge + `vcv-push3`) | Accepted |
| [ADR-0002](0002-rust-core-with-c11-abi.md) | Rust Core with Auto-Generated C11 ABI (`push3.h`) & Thin C++ VCV Shell | Accepted |
| [ADR-0003](0003-pure-rust-native-usb-via-nusb.md) | Pure-Rust Native OS USB Transport (`nusb`) over `libusb` | Accepted |
| [ADR-0004](0004-headless-cpu-2d-renderer-tiny-skia.md) | Headless CPU 2D Renderer (`tiny-skia` + `fontdue`) over NanoVG & Blend2D | Accepted |
| [ADR-0005](0005-ableton-live-vst-takeover-via-m4l-bridge.md) | Ableton Live VST Takeover via Max for Live Bridge | Accepted |
| [ADR-0007](0007-local-first-tdd-sdd-and-simulator-strategy.md) | Local-First TDD, SDD, Golden-Image Testing & Hardware Simulator Strategy | Accepted |

*(See [`vcv-push3/docs/adr/0006-vcv-core-hub-and-expander-architecture.md`](../../../vcv-push3/docs/adr/0006-vcv-core-hub-and-expander-architecture.md) for the VCV Rack Core Hub + Expander ADR.)*
