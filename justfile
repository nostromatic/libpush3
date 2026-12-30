# Local-First SDD/TDD Task Runner (no CI)
set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

default:
    @just --list

# Full local quality gate before commits
check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    cargo test --workspace --doc
    cargo deny check licenses

# Format code
fmt:
    cargo fmt --all

# Run fast unit, doc, fixture & proptest suites (no hardware required)
test:
    cargo test --workspace
    cargo test --workspace --doc

# Run Hardware-in-the-Loop tests with physical Push 3 connected
hil:
    cargo test --workspace -- --ignored --nocapture

# Inspect Push 3 USB descriptors & OS MIDI ports
probe-info:
    cargo run --release -p push3-probe -- info

# Stream 60 fps test patterns to the physical Push 3 960x160 LCD
probe-display seconds="5" pattern="bars":
    cargo run --release -p push3-probe -- display --seconds {{seconds}} --pattern {{pattern}}

# Monitor decoded Push 3 MIDI / MPE / Jog Wheel / Button events live
probe-midi seconds="20":
    cargo run --release -p push3-probe -- midi --mpe --seconds {{seconds}}

# Light up an RGB rainbow across all 64 pads
probe-leds:
    cargo run --release -p push3-probe -- led-test

# Regenerate the C11 SDK header (`include/push3/push3.h`) from `push3-ffi`
headers:
    cbindgen --config crates/push3-ffi/cbindgen.toml --crate push3-ffi --output include/push3/push3.h

# Launch the interactive desktop Push 3 simulator (no hardware required)
sim:
    cargo run --release -p push3-sim

# Stream interactive `push3-ui` screens to the physical Push 3 LCD at 60 fps
probe-ui seconds="20":
    cargo run --release -p push3-probe -- ui-demo --seconds {{seconds}}

# Clear all pad and button LEDs
probe-clear:
    cargo run --release -p push3-probe -- clear-leds
