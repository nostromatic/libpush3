# Local-First SDD/TDD Task Runner (no CI)
set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

default:
    @just --list

# Full local quality gate before commits
check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo deny check licenses

# Format code
fmt:
    cargo fmt --all

# Run fast unit + proptest suites (no hardware required)
test:
    cargo test --workspace

# Run Hardware-in-the-Loop tests with physical Push 3 connected
hil:
    cargo test --workspace -- --ignored --nocapture

# M0: Inspect Push 3 USB descriptors & Windows MIDI ports
probe-info:
    cargo run -p push3-probe -- info

# M0: Stream test color bars to the physical Push 3 960x160 display
probe-display seconds="5" pattern="bars" header="ffcc":
    cargo run -p push3-probe -- display --seconds {{seconds}} --pattern {{pattern}} --header {{header}}

# M0: Monitor & record Push 3 MIDI/SysEx/Jog Wheel/MPE events
probe-midi seconds="20":
    cargo run -p push3-probe -- midi --seconds {{seconds}}

# M0: Light up an RGB rainbow on the 8x8 pads
probe-leds:
    cargo run -p push3-probe -- led-test
