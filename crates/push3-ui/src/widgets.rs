//! Reusable 8-column Push 3 widget primitives (`REQ-LIB-051`).
//!
//! Push 3's LCD is `960 px` wide, aligning naturally to **8 physical columns of `120 px`**
//! directly under the 8 touch-sensitive encoders and between the 8 Upper / 8 Lower display buttons.

use std::f32::consts::PI;

use crate::canvas::{FontFace, Push3Canvas, TextAlign};
use crate::theme::{Color, Theme};

/// Width of one physical Push 3 encoder / button column (`960 / 8 = 120 px`).
pub const COLUMN_WIDTH: f32 = 120.0;

/// Slot descriptor for the top display bar aligned with Upper Display buttons (`CC 102..109`).
#[derive(Debug, Clone, Copy)]
pub struct HeaderSlot<'a> {
    /// Short tab / button label.
    pub label: &'a str,
    /// Highlights this slot as active.
    pub active: bool,
    /// Optional top accent color (falls back to column accent).
    pub accent: Option<Color>,
}

/// Slot descriptor for the bottom display bar aligned with Lower Display buttons (`CC 20..27`).
#[derive(Debug, Clone, Copy)]
pub struct FooterSlot<'a> {
    /// Short action / mode label.
    pub label: &'a str,
    /// Highlights this slot as active/armed.
    pub active: bool,
    /// Optional accent color.
    pub accent: Option<Color>,
}

/// State descriptor for a Push 3 encoder rotary dial widget.
#[derive(Debug, Clone, Copy)]
pub struct RotaryDialSpec<'a> {
    /// Parameter name (e.g., `"Cutoff"`, `"Resonance"`).
    pub name: &'a str,
    /// Formatted value string (e.g., `"1.42 kHz"`, `"-6.0 dB"`, `"Saw"`).
    pub value_text: &'a str,
    /// Normalized parameter position (`0.0..=1.0`).
    pub normalized: f32,
    /// When `true`, arc fills from center (`0.5`) rather than from left (`0.0`).
    pub bipolar: bool,
    /// Highlights the column when the user's finger touches the encoder cap.
    pub touched: bool,
    /// Optional column accent color override.
    pub accent: Option<Color>,
}

/// Row descriptor for a Jog Wheel–driven scrollable menu / module browser list.
#[derive(Debug, Clone, Copy)]
pub struct ListItem<'a> {
    /// Main item label (e.g., `"Mutable Instruments — Plaits"`).
    pub title: &'a str,
    /// Right-aligned metadata tag (e.g., `"14 params"`, `"Row 1"`).
    pub badge: &'a str,
    /// Optional color dot on the left of the row.
    pub accent: Option<Color>,
}

/// Step cell state for the Push 3 step sequencer view.
#[derive(Debug, Clone, Copy)]
pub struct StepCell {
    /// Whether this step triggers.
    pub active: bool,
    /// Normalized velocity (`0.0..=1.0`).
    pub velocity: f32,
    /// Normalized probability (`0.0..=1.0`).
    pub probability: f32,
    /// Whether a parameter lock is active on this step.
    pub has_p_lock: bool,
}

/// Draws the 8-column header bar (`y = 0..22 px`) aligned with Upper Display buttons.
pub fn draw_header_bar(canvas: &mut Push3Canvas, theme: &Theme, slots: &[HeaderSlot<'_>; 8]) {
    for (col, slot) in slots.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = (col as f32) * COLUMN_WIDTH;
        let accent = slot.accent.unwrap_or(theme.column_accents[col]);
        if slot.active {
            canvas.fill_rounded_rect(
                x + 3.0,
                2.0,
                COLUMN_WIDTH - 6.0,
                20.0,
                4.0,
                theme.selection_bg,
            );
            canvas.fill_rect(x + 6.0, 2.0, COLUMN_WIDTH - 12.0, 2.5, accent);
        } else {
            canvas.fill_rounded_rect(x + 3.0, 2.0, COLUMN_WIDTH - 6.0, 20.0, 4.0, theme.surface);
        }
        let text_color = if slot.active {
            theme.text_primary
        } else {
            theme.text_muted
        };
        canvas.draw_text(
            slot.label,
            x + 6.0,
            16.0,
            COLUMN_WIDTH - 12.0,
            if slot.active {
                FontFace::PixelBold
            } else {
                FontFace::Pixel
            },
            10.0,
            TextAlign::Center,
            text_color,
        );
    }
}

/// Draws the 8-column footer bar (`y = 138..160 px`) aligned with Lower Display buttons.
pub fn draw_footer_bar(canvas: &mut Push3Canvas, theme: &Theme, slots: &[FooterSlot<'_>; 8]) {
    for (col, slot) in slots.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = (col as f32) * COLUMN_WIDTH;
        let accent = slot.accent.unwrap_or(theme.column_accents[col]);
        let bg = if slot.active {
            theme.selection_bg
        } else {
            theme.surface
        };
        canvas.fill_rounded_rect(x + 3.0, 138.0, COLUMN_WIDTH - 6.0, 20.0, 4.0, bg);
        if slot.active {
            canvas.fill_rect(x + 6.0, 155.5, COLUMN_WIDTH - 12.0, 2.5, accent);
        }
        let text_color = if slot.active {
            theme.text_primary
        } else {
            theme.text_muted
        };
        canvas.draw_text(
            slot.label,
            x + 6.0,
            151.0,
            COLUMN_WIDTH - 12.0,
            if slot.active {
                FontFace::PixelBold
            } else {
                FontFace::Pixel
            },
            10.0,
            TextAlign::Center,
            text_color,
        );
    }
}

/// Draws a Push 3 encoder rotary dial inside column `col` (`0..8`, vertical span `y = 26..134 px`).
pub fn draw_rotary_dial(
    canvas: &mut Push3Canvas,
    theme: &Theme,
    col: usize,
    spec: &RotaryDialSpec<'_>,
) {
    if col >= 8 {
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let x = (col as f32) * COLUMN_WIDTH;
    let accent = spec.accent.unwrap_or(theme.column_accents[col]);
    let card_x = x + 3.0;
    let card_w = COLUMN_WIDTH - 6.0;

    let bg = if spec.touched {
        theme.selection_bg
    } else {
        theme.surface
    };
    canvas.fill_rounded_rect(card_x, 26.0, card_w, 108.0, 6.0, bg);
    if spec.touched {
        canvas.stroke_rounded_rect(card_x + 0.75, 26.75, card_w - 1.5, 106.5, 6.0, 1.5, accent);
    }

    // Parameter label at top of card
    canvas.draw_text(
        spec.name,
        card_x + 6.0,
        41.0,
        card_w - 12.0,
        if spec.touched {
            FontFace::PixelBold
        } else {
            FontFace::Pixel
        },
        10.0,
        TextAlign::Center,
        if spec.touched {
            theme.text_primary
        } else {
            theme.text_muted
        },
    );

    // Rotary arc gauge (270-degree sweep from 135° to 405°)
    let cx = x + COLUMN_WIDTH * 0.5;
    let cy = 82.0;
    let radius = 24.0;
    let start_rad = 0.75 * PI;
    let end_rad = 2.25 * PI;
    let val = spec.normalized.clamp(0.0, 1.0);
    let val_rad = start_rad + (end_rad - start_rad) * val;

    canvas.draw_arc(cx, cy, radius, start_rad, end_rad, 4.5, theme.border);
    if spec.bipolar {
        let mid_rad = 1.5 * PI;
        let (a0, a1) = if val_rad >= mid_rad {
            (mid_rad, val_rad)
        } else {
            (val_rad, mid_rad)
        };
        canvas.draw_arc(cx, cy, radius, a0, a1, 5.0, accent);
    } else {
        canvas.draw_arc(cx, cy, radius, start_rad, val_rad, 5.0, accent);
    }

    // Pointer tick from center toward current angle
    let tip_x = cx + (radius - 5.0) * val_rad.cos();
    let tip_y = cy + (radius - 5.0) * val_rad.sin();
    canvas.draw_line(cx, cy, tip_x, tip_y, 2.2, theme.text_primary);

    // Formatted numeric value readout at bottom of card
    canvas.draw_text(
        spec.value_text,
        card_x + 4.0,
        125.0,
        card_w - 8.0,
        FontFace::PixelBold,
        10.0,
        TextAlign::Center,
        theme.text_primary,
    );
}

/// Draws a Jog Wheel–driven scrollable list (e.g., VCV Rack Zero-Mouse Patch Module Browser).
#[allow(clippy::too_many_arguments)]
pub fn draw_scrollable_list(
    canvas: &mut Push3Canvas,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    items: &[ListItem<'_>],
    selected_idx: usize,
) {
    canvas.fill_rounded_rect(x, y, w, h, 6.0, theme.surface);
    canvas.draw_text(
        title,
        x + 10.0,
        y + 15.0,
        w - 20.0,
        FontFace::PixelBold,
        10.0,
        TextAlign::Left,
        theme.accent,
    );
    canvas.draw_line(x + 8.0, y + 22.0, x + w - 8.0, y + 22.0, 1.0, theme.border);

    if items.is_empty() {
        canvas.draw_text(
            "(empty)",
            x + 10.0,
            y + 48.0,
            w - 20.0,
            FontFace::Pixel,
            10.0,
            TextAlign::Center,
            theme.text_muted,
        );
        return;
    }

    let row_h = 20.0f32;
    let body_y = y + 26.0;
    #[allow(clippy::cast_sign_loss)]
    let visible_rows = (((h - 30.0) / row_h).floor() as usize).max(1);
    let clamped_sel = selected_idx.min(items.len() - 1);
    let scroll_top = clamped_sel
        .saturating_sub(visible_rows / 2)
        .min(items.len().saturating_sub(visible_rows));

    for (vis_i, item) in items.iter().skip(scroll_top).take(visible_rows).enumerate() {
        let idx = scroll_top + vis_i;
        let is_sel = idx == clamped_sel;
        #[allow(clippy::cast_precision_loss)]
        let ry = body_y + (vis_i as f32) * row_h;

        if is_sel {
            canvas.fill_rounded_rect(x + 6.0, ry, w - 18.0, row_h - 2.0, 4.0, theme.selection_bg);
            canvas.fill_rect(
                x + 6.0,
                ry + 2.0,
                3.0,
                row_h - 6.0,
                item.accent.unwrap_or(theme.accent),
            );
        }

        let title_col = if is_sel {
            theme.text_primary
        } else {
            theme.text_muted
        };
        canvas.draw_text(
            item.title,
            x + 14.0,
            ry + 13.0,
            w - 110.0,
            if is_sel {
                FontFace::PixelBold
            } else {
                FontFace::Pixel
            },
            10.0,
            TextAlign::Left,
            title_col,
        );
        canvas.draw_text(
            item.badge,
            x + w - 96.0,
            ry + 13.0,
            78.0,
            FontFace::Pixel,
            10.0,
            TextAlign::Right,
            theme.text_muted,
        );
    }

    // Minimalist scrollbar thumb on the right edge
    if items.len() > visible_rows {
        let track_h = h - 32.0;
        #[allow(clippy::cast_precision_loss)]
        let thumb_h = (track_h * (visible_rows as f32 / items.len() as f32)).max(12.0);
        #[allow(clippy::cast_precision_loss)]
        let thumb_y = body_y
            + (track_h - thumb_h) * (scroll_top as f32 / (items.len() - visible_rows) as f32);
        canvas.fill_rounded_rect(x + w - 8.0, body_y, 3.5, track_h, 2.0, theme.border);
        canvas.fill_rounded_rect(x + w - 8.0, thumb_y, 3.5, thumb_h, 2.0, theme.accent);
    }
}

/// Draws a live oscilloscope / CV trace (`samples` normalized `-1.0..=+1.0`) inside `(x, y, w, h)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_waveform_scope(
    canvas: &mut Push3Canvas,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    samples: &[f32],
    trace_color: Color,
) {
    canvas.fill_rounded_rect(x, y, w, h, 6.0, theme.surface);
    let plot_top = y + 18.0;
    let plot_h = (h - 24.0).max(8.0);
    let mid_y = plot_top + plot_h * 0.5;
    canvas.draw_line(x + 6.0, mid_y, x + w - 6.0, mid_y, 1.0, theme.border);

    if samples.len() >= 2 {
        let inner_w = w - 12.0;
        let amp = plot_h * 0.48;
        #[allow(clippy::cast_precision_loss)]
        let denom = (samples.len() - 1) as f32;
        let pts: Vec<(f32, f32)> = samples
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                #[allow(clippy::cast_precision_loss)]
                let px = x + 6.0 + inner_w * (i as f32 / denom);
                let py = mid_y - s.clamp(-1.0, 1.0) * amp;
                (px, py)
            })
            .collect();
        canvas.draw_polyline(&pts, 2.0, trace_color);
    }

    canvas.draw_text(
        label,
        x + 8.0,
        y + 13.0,
        w - 16.0,
        FontFace::Pixel,
        10.0,
        TextAlign::Left,
        theme.text_muted,
    );
}

/// Draws a 16-step sequencer overview row with velocity bars, p-lock dots, and active playhead.
#[allow(clippy::too_many_arguments)]
pub fn draw_step_sequencer(
    canvas: &mut Push3Canvas,
    theme: &Theme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    steps: &[StepCell],
    playhead: Option<usize>,
    accent: Color,
) {
    canvas.fill_rounded_rect(x, y, w, h, 6.0, theme.surface);
    if steps.is_empty() {
        return;
    }

    let pad = 6.0;
    #[allow(clippy::cast_precision_loss)]
    let cell_w = (w - pad * 2.0) / (steps.len() as f32);
    let bar_max_h = h - 22.0;

    for (i, step) in steps.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let cx = x + pad + (i as f32) * cell_w;
        let is_playhead = playhead == Some(i);
        let beat_bg = if (i / 4) % 2 == 0 {
            Color::rgb(36, 39, 50)
        } else {
            Color::rgb(26, 28, 36)
        };
        canvas.fill_rounded_rect(cx + 1.5, y + 6.0, cell_w - 3.0, h - 12.0, 3.0, beat_bg);

        if step.active {
            let bh = (bar_max_h * step.velocity.clamp(0.1, 1.0)).max(4.0);
            let by = y + h - 8.0 - bh;
            let col = if is_playhead {
                theme.text_primary
            } else {
                accent
            };
            canvas.fill_rounded_rect(cx + 3.5, by, cell_w - 7.0, bh, 2.0, col);
        }

        if step.has_p_lock {
            canvas.fill_rect(
                cx + cell_w * 0.5 - 2.0,
                y + 9.0,
                4.0,
                4.0,
                Color::rgb(255, 220, 64),
            );
        }
        if is_playhead {
            canvas.stroke_rounded_rect(
                cx + 1.5,
                y + 6.0,
                cell_w - 3.0,
                h - 12.0,
                3.0,
                1.5,
                theme.text_primary,
            );
        }
    }
}

/// Draws a centered non-blocking toast notification overlay on top of the active screen.
pub fn draw_toast(canvas: &mut Push3Canvas, theme: &Theme, title: &str, subtitle: &str) {
    let w = 420.0;
    let h = 58.0;
    let x = (960.0 - w) * 0.5;
    let y = (160.0 - h) * 0.5;
    canvas.fill_rounded_rect(x, y, w, h, 8.0, Color::rgba(18, 20, 28, 240));
    canvas.stroke_rounded_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 8.0, 1.5, theme.accent);
    canvas.draw_text(
        title,
        x + 12.0,
        y + 26.0,
        w - 24.0,
        FontFace::Pixel,
        16.0,
        TextAlign::Center,
        theme.text_primary,
    );
    canvas.draw_text(
        subtitle,
        x + 12.0,
        y + 46.0,
        w - 24.0,
        FontFace::PixelBold,
        10.0,
        TextAlign::Center,
        theme.accent,
    );
}
