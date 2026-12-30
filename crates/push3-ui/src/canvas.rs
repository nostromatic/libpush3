//! Offscreen `960x160` CPU 2D vector & typography canvas backed by `tiny-skia` and `fontdue`.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use fontdue::{Font, FontSettings, Metrics};
use push3_core::constants::{DISPLAY_HEIGHT, DISPLAY_WIDTH};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::pixel_font::{CELL_WIDTH, draw_pixel_text_into_pixmap, measure_pixel_text};
use crate::theme::Color;

static FONT_SANS_BYTES: &[u8] = include_bytes!("../assets/fonts/Nunito-Bold.ttf");
static FONT_MONO_BYTES: &[u8] = include_bytes!("../assets/fonts/ShareTechMono-Regular.ttf");

/// Embedded open-source typeface selector (SIL OFL 1.1 vector + built-in 1:1 crisp pixel font).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFace {
    /// Razor-sharp 1:1 pixel-exact bitmap font (`5x9` with descenders, zero AA blur) — default for Push 3 LCD.
    Pixel,
    /// Bold 1:1 pixel-exact bitmap font (2px horizontal stems, zero AA blur) for active tabs & values.
    PixelBold,
    /// Clean geometric sans-serif (`Nunito Bold`, anti-aliased) for large `>= 16px` headings.
    Sans,
    /// Monospace (`Share Tech Mono`, anti-aliased) for large vector readouts.
    Mono,
}

/// Horizontal text alignment inside a bounding width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    /// Left-aligned starting at `x`.
    Left,
    /// Centered within `[x, x + max_width]`.
    Center,
    /// Right-aligned against `x + max_width`.
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: FontFace,
    ch: char,
    px_tenths: u16,
}

/// Headless `960x160` CPU rendering canvas producing `RGBA8888` pixels for Push 3 (`REQ-LIB-050`).
pub struct Push3Canvas {
    pixmap: Pixmap,
    font_sans: Font,
    font_mono: Font,
    glyph_cache: HashMap<GlyphKey, (Metrics, Vec<u8>)>,
    rgba_out: Vec<u8>,
}

impl std::fmt::Debug for Push3Canvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Push3Canvas")
            .field("width", &DISPLAY_WIDTH)
            .field("height", &DISPLAY_HEIGHT)
            .field("cached_glyphs", &self.glyph_cache.len())
            .finish_non_exhaustive()
    }
}

impl Default for Push3Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Push3Canvas {
    /// Allocates a new `960x160` headless CPU canvas with embedded fonts loaded.
    ///
    /// # Panics
    /// Never panics under normal builds; only if bundled compile-time font assets were corrupted.
    pub fn new() -> Self {
        let pixmap = Pixmap::new(DISPLAY_WIDTH as u32, DISPLAY_HEIGHT as u32)
            .expect("960x160 is a valid pixmap size");
        let font_sans = Font::from_bytes(FONT_SANS_BYTES, FontSettings::default())
            .expect("embedded Nunito-Bold.ttf is valid");
        let font_mono = Font::from_bytes(FONT_MONO_BYTES, FontSettings::default())
            .expect("embedded ShareTechMono-Regular.ttf is valid");

        Self {
            pixmap,
            font_sans,
            font_mono,
            glyph_cache: HashMap::with_capacity(256),
            rgba_out: vec![0u8; DISPLAY_WIDTH * DISPLAY_HEIGHT * 4],
        }
    }

    /// Clears the entire `960x160` canvas to a solid color.
    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(color.to_skia());
    }

    /// Draws an axis-aligned filled rectangle.
    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let Some(rect) = Rect::from_xywh(x, y, w, h) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        self.pixmap
            .fill_rect(rect, &paint, Transform::identity(), None);
    }

    /// Draws a filled rounded rectangle.
    pub fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        let Some(path) = build_rounded_rect_path(x, y, w, h, radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    /// Draws a stroked rounded rectangle outline.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_width: f32,
        color: Color,
    ) {
        let Some(path) = build_rounded_rect_path(x, y, w, h, radius) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width: stroke_width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// Draws an anti-aliased line segment.
    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// Draws an anti-aliased circular arc (used by rotary parameter dials).
    /// Angles are in radians (`0` = 3 o'clock, increasing clockwise).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start_rad: f32,
        end_rad: f32,
        width: f32,
        color: Color,
    ) {
        let sweep = end_rad - start_rad;
        if sweep.abs() < 1e-4 || radius <= 0.0 {
            return;
        }
        #[allow(clippy::cast_sign_loss)]
        let segments = ((sweep.abs() / (PI / 24.0)).ceil() as usize).clamp(4, 96);
        let mut pb = PathBuilder::new();
        for i in 0..=segments {
            #[allow(clippy::cast_precision_loss)]
            let t = (i as f32) / (segments as f32);
            let angle = start_rad + sweep * t;
            let px = cx + radius * angle.cos();
            let py = cy + radius * angle.sin();
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// Draws an anti-aliased polyline (used for real-time CV/audio scopes).
    pub fn draw_polyline(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        if points.len() < 2 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            pb.line_to(x, y);
        }
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    fn vector_font(&self, face: FontFace) -> Option<&Font> {
        match face {
            FontFace::Sans => Some(&self.font_sans),
            FontFace::Mono => Some(&self.font_mono),
            FontFace::Pixel | FontFace::PixelBold => None,
        }
    }

    const fn pixel_scale(size_px: f32) -> usize {
        if size_px >= 15.0 { 2 } else { 1 }
    }

    /// Measures pixel width of a string at the given font face and pixel size.
    pub fn measure_text(&self, text: &str, face: FontFace, size_px: f32) -> f32 {
        match face {
            FontFace::Pixel | FontFace::PixelBold => {
                let scale = Self::pixel_scale(size_px);
                let bold = face == FontFace::PixelBold;
                #[allow(clippy::cast_precision_loss)]
                {
                    measure_pixel_text(text, scale, bold) as f32
                }
            }
            FontFace::Sans | FontFace::Mono => {
                let Some(font) = self.vector_font(face) else {
                    return 0.0;
                };
                text.chars()
                    .map(|ch| font.metrics(ch, size_px).advance_width)
                    .sum()
            }
        }
    }

    /// Draws text aligned inside `[x, x + max_width]` with automatic ellipsis truncation.
    /// `baseline_y` is the typographic baseline in pixels from the top of the `960x160` screen.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        baseline_y: f32,
        max_width: f32,
        face: FontFace,
        size_px: f32,
        align: TextAlign,
        color: Color,
    ) {
        let display_str = self.truncate_to_width(text, face, size_px, max_width);
        let text_w = self.measure_text(&display_str, face, size_px);

        let mut pen_x = match align {
            TextAlign::Left => x,
            TextAlign::Center => x + (max_width - text_w) * 0.5,
            TextAlign::Right => x + (max_width - text_w),
        };

        if matches!(face, FontFace::Pixel | FontFace::PixelBold) {
            let scale = Self::pixel_scale(size_px);
            let bold = face == FontFace::PixelBold;
            draw_pixel_text_into_pixmap(
                self.pixmap.data_mut(),
                &display_str,
                pen_x.round() as i32,
                baseline_y.round() as i32,
                scale,
                bold,
                color,
            );
            return;
        }

        #[allow(clippy::cast_sign_loss)]
        let px_tenths = (size_px.max(1.0) * 10.0).round() as u16;

        for ch in display_str.chars() {
            let key = GlyphKey {
                face,
                ch,
                px_tenths,
            };
            let font = match face {
                FontFace::Mono => &self.font_mono,
                FontFace::Sans | FontFace::Pixel | FontFace::PixelBold => &self.font_sans,
            };
            let (metrics, bitmap) = self
                .glyph_cache
                .entry(key)
                .or_insert_with(|| font.rasterize(ch, size_px));
            #[allow(clippy::cast_precision_loss)]
            let glyph_x = (pen_x + metrics.xmin as f32).round() as i32;
            #[allow(clippy::cast_precision_loss)]
            let glyph_y = (baseline_y - metrics.height as f32 - metrics.ymin as f32).round() as i32;

            blend_glyph_into_pixmap(
                self.pixmap.data_mut(),
                glyph_x,
                glyph_y,
                metrics.width,
                metrics.height,
                bitmap,
                color,
            );
            pen_x += metrics.advance_width;
        }
    }

    fn truncate_to_width(
        &self,
        text: &str,
        face: FontFace,
        size_px: f32,
        max_width: f32,
    ) -> String {
        if self.measure_text(text, face, size_px) <= max_width {
            return text.to_string();
        }
        let ellipsis = "...";
        let ell_w = self.measure_text(ellipsis, face, size_px);
        let mut out = String::new();
        let mut acc = 0.0f32;
        match face {
            FontFace::Pixel | FontFace::PixelBold => {
                let scale = Self::pixel_scale(size_px);
                let bold = face == FontFace::PixelBold;
                #[allow(clippy::cast_precision_loss)]
                let char_adv = ((CELL_WIDTH + usize::from(bold)) * scale) as f32;
                for ch in text.chars() {
                    if acc + char_adv + ell_w > max_width {
                        break;
                    }
                    out.push(ch);
                    acc += char_adv;
                }
            }
            FontFace::Sans | FontFace::Mono => {
                if let Some(font) = self.vector_font(face) {
                    for ch in text.chars() {
                        let adv = font.metrics(ch, size_px).advance_width;
                        if acc + adv + ell_w > max_width {
                            break;
                        }
                        out.push(ch);
                        acc += adv;
                    }
                }
            }
        }
        out.push_str(ellipsis);
        out
    }

    /// Returns straight (non-premultiplied) `960x160` `RGBA8888` bytes (`614,400` bytes)
    /// ready for [`push3_core::Push3Session::submit_rgba`] or golden PNG export.
    pub fn rgba_bytes(&mut self) -> &[u8] {
        // Since Push 3 LCD is always opaque, premultiplied RGBA from tiny-skia over an opaque
        // background already equals straight RGB with alpha=255; copy cleanly into rgba_out.
        for (src, dst) in self
            .pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(self.rgba_out.as_chunks_mut::<4>().0.iter_mut())
        {
            dst.copy_from_slice(&[src[0], src[1], src[2], 255]);
        }
        &self.rgba_out
    }

    /// Saves the current `960x160` canvas to a deterministic PNG file (used by golden-image tests).
    ///
    /// # Errors
    /// Returns an I/O or PNG encoding error if the file cannot be written.
    pub fn save_png(&mut self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let rgba = self.rgba_bytes();
        let file = File::create(path)?;
        let writer = BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, DISPLAY_WIDTH as u32, DISPLAY_HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder.write_header()?;
        png_writer.write_image_data(rgba)?;
        Ok(())
    }
}

#[allow(clippy::many_single_char_names)]
fn build_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let k = r * 0.552_284_8; // cubic Bezier circle approximation constant
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

#[allow(clippy::cast_possible_wrap)]
fn blend_glyph_into_pixmap(
    dst_rgba: &mut [u8],
    glyph_x: i32,
    glyph_y: i32,
    glyph_w: usize,
    glyph_h: usize,
    coverage: &[u8],
    color: Color,
) {
    let fg_a = u16::from(color.a);
    let fg_r = u16::from(color.r);
    let fg_g = u16::from(color.g);
    let fg_b = u16::from(color.b);

    for gy in 0..glyph_h {
        let py = glyph_y + gy as i32;
        if !(0..DISPLAY_HEIGHT as i32).contains(&py) {
            continue;
        }
        #[allow(clippy::cast_sign_loss)]
        let row_base = (py as usize) * DISPLAY_WIDTH;
        for gx in 0..glyph_w {
            let px = glyph_x + gx as i32;
            if !(0..DISPLAY_WIDTH as i32).contains(&px) {
                continue;
            }
            let cov = u16::from(coverage[gy * glyph_w + gx]);
            if cov == 0 {
                continue;
            }
            let alpha = (cov * fg_a) / 255;
            let inv = 255 - alpha;
            #[allow(clippy::cast_sign_loss)]
            let idx = (row_base + px as usize) * 4;
            dst_rgba[idx] = ((fg_r * alpha + u16::from(dst_rgba[idx]) * inv) / 255) as u8;
            dst_rgba[idx + 1] = ((fg_g * alpha + u16::from(dst_rgba[idx + 1]) * inv) / 255) as u8;
            dst_rgba[idx + 2] = ((fg_b * alpha + u16::from(dst_rgba[idx + 2]) * inv) / 255) as u8;
            dst_rgba[idx + 3] = 255;
        }
    }
}
