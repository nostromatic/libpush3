//! Deterministic Golden-Image PNG Regression Tests (`REQ-LIB-052`).
//!
//! Renders every core `push3-ui` showcase screen headlessly into `960x160` RGBA8888 and verifies:
//! 1. Bit-identical determinism across repeated renders.
//! 2. Pixel-for-pixel match against committed golden PNGs in `tests/golden/`
//!    (run with `UPDATE_GOLDEN=1 cargo test -p push3-ui` to intentionally create/refresh baselines).

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use push3_core::constants::{DISPLAY_HEIGHT, DISPLAY_WIDTH, RGBA_FRAME_BYTES};
use push3_ui::demo::{DemoAppState, DemoPage};
use push3_ui::{Push3Canvas, Theme};

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
}

fn load_png_rgba(path: &PathBuf) -> Vec<u8> {
    let decoder = png::Decoder::new(BufReader::new(File::open(path).expect("open golden png")));
    let mut reader = decoder.read_info().expect("read png header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode png frame");
    assert_eq!(info.width, DISPLAY_WIDTH as u32);
    assert_eq!(info.height, DISPLAY_HEIGHT as u32);
    buf.truncate(info.buffer_size());
    buf
}

fn assert_matches_golden(name: &str, state: &DemoAppState) {
    let theme = Theme::default();
    let mut canvas_a = Push3Canvas::new();
    state.render(&mut canvas_a, &theme);
    let bytes_a = canvas_a.rgba_bytes().to_vec();
    assert_eq!(bytes_a.len(), RGBA_FRAME_BYTES);

    // Determinism check: a fresh canvas produces bit-identical output
    let mut canvas_b = Push3Canvas::new();
    state.render(&mut canvas_b, &theme);
    assert_eq!(
        bytes_a,
        canvas_b.rgba_bytes(),
        "non-deterministic render for {name}"
    );

    let path = golden_path(name);
    if std::env::var("UPDATE_GOLDEN").is_ok() || !path.exists() {
        canvas_a.save_png(&path).expect("save golden png");
    }

    let expected = load_png_rgba(&path);
    assert_eq!(
        bytes_a, expected,
        "golden-image mismatch for {name}! Run UPDATE_GOLDEN=1 cargo test -p push3-ui if intentional."
    );
}

#[test]
fn golden_parameter_bank_screen() {
    let state = DemoAppState {
        page: DemoPage::ParameterBank,
        ..DemoAppState::default()
    };
    assert_matches_golden("m1_parameter_bank.png", &state);
}

#[test]
fn golden_module_browser_screen() {
    let state = DemoAppState {
        page: DemoPage::ModuleBrowser,
        ..DemoAppState::default()
    };
    assert_matches_golden("m1_module_browser.png", &state);
}

#[test]
fn golden_sequencer_scope_screen() {
    let state = DemoAppState {
        page: DemoPage::SequencerScope,
        ..DemoAppState::default()
    };
    assert_matches_golden("m1_sequencer_scope.png", &state);
}

#[test]
fn golden_toast_overlay_screen() {
    let state = DemoAppState {
        page: DemoPage::ParameterBank,
        toast: Some((
            "SCALE: C MINOR (IN-KEY)".to_string(),
            "MPE MODE ACTIVE • 60 FPS".to_string(),
        )),
        ..DemoAppState::default()
    };
    assert_matches_golden("m1_toast_overlay.png", &state);
}
