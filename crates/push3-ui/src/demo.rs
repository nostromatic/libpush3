//! Interactive showcase screens demonstrating all `push3-ui` widgets
//! (used by `push3-sim`, `push3-probe ui-demo`, and golden-image PNG tests).

use std::f32::consts::TAU;

use crate::canvas::Push3Canvas;
use crate::theme::{Color, Theme};
use crate::widgets::{
    FooterSlot, HeaderSlot, ListItem, RotaryDialSpec, StepCell, draw_footer_bar, draw_header_bar,
    draw_rotary_dial, draw_scrollable_list, draw_step_sequencer, draw_toast, draw_waveform_scope,
};

/// Active showcase page in [`DemoAppState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoPage {
    /// 8-column parameter bank of touch-sensitive rotary dials.
    ParameterBank,
    /// Zero-mouse VCV Rack patch module browser + live preview scope.
    ModuleBrowser,
    /// Multi-track step sequencer + real-time CV/audio oscilloscope.
    SequencerScope,
}

/// Interactive state backing the M1 `push3-ui` showcase screens.
#[derive(Debug, Clone)]
pub struct DemoAppState {
    /// Currently visible showcase page.
    pub page: DemoPage,
    /// Normalized parameter values (`0.0..=1.0`) for the 8 main encoders.
    pub dial_values: [f32; 8],
    /// Capacitive touch flags for the 8 main encoders.
    pub dial_touched: [bool; 8],
    /// Highlighted row in the simulated patch module browser.
    pub browser_selected: usize,
    /// Active step playhead (`0..16`).
    pub playhead: usize,
    /// Animation phase in radians for the live oscilloscope.
    pub scope_phase: f32,
    /// Optional active toast banner (`(title, subtitle)`).
    pub toast: Option<(String, String)>,
    /// Whether encoder Fine (`10x`) mode is currently active (highlights `Fine` footer tab).
    pub fine_active: bool,
    /// Optional dynamic label override for footer slot 0 (defaults to `"Bank 1"`).
    pub footer_slot0_label: Option<String>,
    /// Optional dynamic label override for footer slot 1 (defaults to `"Bank 2"`).
    pub footer_slot1_label: Option<String>,
    /// Whether footer slot 1 is highlighted active.
    pub footer_slot1_active: bool,
}

impl Default for DemoAppState {
    fn default() -> Self {
        Self {
            page: DemoPage::ParameterBank,
            dial_values: [0.64, 0.32, 0.50, 0.78, 0.22, 0.45, 0.85, 0.60],
            dial_touched: [false, false, true, false, false, false, false, false],
            browser_selected: 1,
            playhead: 4,
            scope_phase: 0.0,
            toast: None,
            fine_active: false,
            footer_slot0_label: None,
            footer_slot1_label: None,
            footer_slot1_active: false,
        }
    }
}

impl DemoAppState {
    /// Renders the current showcase page onto `canvas`.
    pub fn render(&self, canvas: &mut Push3Canvas, theme: &Theme) {
        canvas.clear(theme.background);

        let headers = [
            HeaderSlot {
                label: "PARAMS",
                active: self.page == DemoPage::ParameterBank,
                accent: None,
            },
            HeaderSlot {
                label: "PATCH",
                active: self.page == DemoPage::ModuleBrowser,
                accent: None,
            },
            HeaderSlot {
                label: "SEQ",
                active: self.page == DemoPage::SequencerScope,
                accent: None,
            },
            HeaderSlot {
                label: "MPE",
                active: false,
                accent: None,
            },
            HeaderSlot {
                label: "MATRIX",
                active: false,
                accent: None,
            },
            HeaderSlot {
                label: "SCALE",
                active: false,
                accent: None,
            },
            HeaderSlot {
                label: "CLOCK",
                active: false,
                accent: None,
            },
            HeaderSlot {
                label: "SETUP",
                active: false,
                accent: None,
            },
        ];
        draw_header_bar(canvas, theme, &headers);

        match self.page {
            DemoPage::ParameterBank => self.render_parameter_bank(canvas, theme),
            DemoPage::ModuleBrowser => self.render_module_browser(canvas, theme),
            DemoPage::SequencerScope => self.render_sequencer_scope(canvas, theme),
        }

        let slot0 = self.footer_slot0_label.as_deref().unwrap_or("Bank 1");
        let slot1 = self.footer_slot1_label.as_deref().unwrap_or("Bank 2");
        let footers = [
            FooterSlot {
                label: slot0,
                active: true,
                accent: None,
            },
            FooterSlot {
                label: slot1,
                active: self.footer_slot1_active,
                accent: None,
            },
            FooterSlot {
                label: "Fine",
                active: self.fine_active,
                accent: Some(Color::rgb(64, 206, 255)),
            },
            FooterSlot {
                label: "Learn",
                active: false,
                accent: None,
            },
            FooterSlot {
                label: "MPE ON",
                active: true,
                accent: Some(Color::rgb(96, 220, 128)),
            },
            FooterSlot {
                label: "124 BPM",
                active: false,
                accent: None,
            },
            FooterSlot {
                label: "C Minor",
                active: false,
                accent: None,
            },
            FooterSlot {
                label: "libpush3",
                active: false,
                accent: None,
            },
        ];
        draw_footer_bar(canvas, theme, &footers);

        if let Some((ref title, ref sub)) = self.toast {
            draw_toast(canvas, theme, title, sub);
        }
    }

    fn render_parameter_bank(&self, canvas: &mut Push3Canvas, theme: &Theme) {
        const NAMES: [&str; 8] = [
            "Cutoff",
            "Resonance",
            "FM Index",
            "Morph",
            "Decay",
            "Drive",
            "Reverb",
            "Master",
        ];
        const BIPOLAR: [bool; 8] = [false, false, true, false, false, false, false, false];

        for col in 0..8 {
            let v = self.dial_values[col];
            let formatted = match col {
                0 => format!("{:.0} Hz", 40.0 * (250.0_f32).powf(v)),
                1 | 3 | 5 | 6 => format!("{:.0}%", v * 100.0),
                2 => format!("{:+.0}%", (v - 0.5) * 200.0),
                4 => format!("{:.0} ms", 10.0 + v * 1990.0),
                _ => format!("{:+.1} dB", (v - 0.8) * 30.0),
            };
            let spec = RotaryDialSpec {
                name: NAMES[col],
                value_text: &formatted,
                normalized: v,
                bipolar: BIPOLAR[col],
                touched: self.dial_touched[col],
                accent: None,
            };
            draw_rotary_dial(canvas, theme, col, &spec);
        }
    }

    fn render_module_browser(&self, canvas: &mut Push3Canvas, theme: &Theme) {
        let modules = [
            ListItem {
                title: "Audible Instruments - Plaits",
                badge: "12 params",
                accent: Some(theme.column_accents[0]),
            },
            ListItem {
                title: "VCV - VCF Ladder Filter",
                badge: "6 params",
                accent: Some(theme.column_accents[2]),
            },
            ListItem {
                title: "Befaco - Rampage",
                badge: "14 params",
                accent: Some(theme.column_accents[3]),
            },
            ListItem {
                title: "Plateau - Plate Reverb",
                badge: "10 params",
                accent: Some(theme.column_accents[4]),
            },
            ListItem {
                title: "Fundamental - VCA Mix",
                badge: "5 params",
                accent: Some(theme.column_accents[5]),
            },
            ListItem {
                title: "Push3 Seq - Track 1",
                badge: "16 steps",
                accent: Some(theme.column_accents[6]),
            },
        ];

        draw_scrollable_list(
            canvas,
            theme,
            4.0,
            26.0,
            560.0,
            108.0,
            "PATCH MODULES (JOG WHEEL TO BROWSE)",
            &modules,
            self.browser_selected,
        );

        let scope_samples = self.generate_demo_wave(128);
        draw_waveform_scope(
            canvas,
            theme,
            572.0,
            26.0,
            384.0,
            108.0,
            "LIVE SCOPE (CH 1)",
            &scope_samples,
            theme.column_accents[3],
        );
    }

    #[allow(clippy::too_many_lines)]
    fn render_sequencer_scope(&self, canvas: &mut Push3Canvas, theme: &Theme) {
        let steps: [StepCell; 16] = [
            StepCell {
                active: true,
                velocity: 0.95,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: false,
                velocity: 0.0,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.55,
                probability: 0.8,
                has_p_lock: true,
            },
            StepCell {
                active: true,
                velocity: 0.72,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.90,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: false,
                velocity: 0.0,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.65,
                probability: 0.7,
                has_p_lock: false,
            },
            StepCell {
                active: false,
                velocity: 0.0,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.88,
                probability: 1.0,
                has_p_lock: true,
            },
            StepCell {
                active: true,
                velocity: 0.40,
                probability: 0.6,
                has_p_lock: false,
            },
            StepCell {
                active: false,
                velocity: 0.0,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.78,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.92,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: false,
                velocity: 0.0,
                probability: 1.0,
                has_p_lock: false,
            },
            StepCell {
                active: true,
                velocity: 0.62,
                probability: 0.9,
                has_p_lock: true,
            },
            StepCell {
                active: true,
                velocity: 0.50,
                probability: 0.5,
                has_p_lock: false,
            },
        ];

        draw_step_sequencer(
            canvas,
            theme,
            4.0,
            26.0,
            640.0,
            108.0,
            &steps,
            Some(self.playhead % 16),
            theme.column_accents[0],
        );

        let scope_samples = self.generate_demo_wave(96);
        draw_waveform_scope(
            canvas,
            theme,
            652.0,
            26.0,
            304.0,
            108.0,
            "MOD OUT 1",
            &scope_samples,
            theme.column_accents[2],
        );
    }

    fn generate_demo_wave(&self, count: usize) -> Vec<f32> {
        let freq = 1.5 + self.dial_values[0] * 4.0;
        let fm = self.dial_values[2] * 1.8;
        #[allow(clippy::cast_precision_loss)]
        let denom = count.max(1) as f32;
        (0..count)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let t = (i as f32) / denom;
                let base = TAU * freq * t + self.scope_phase;
                (base + fm * (base * 2.0).sin()).sin() * 0.85
            })
            .collect()
    }
}
