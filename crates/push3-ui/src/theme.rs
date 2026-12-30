//! Color types and studio-dark theme tuned for Push 3's `960x160` color LCD.

/// Non-premultiplied 8-bit sRGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    /// Red (`0..=255`).
    pub r: u8,
    /// Green (`0..=255`).
    pub g: u8,
    /// Blue (`0..=255`).
    pub b: u8,
    /// Alpha (`0..=255`).
    pub a: u8,
}

impl Color {
    /// Creates an opaque RGB color (`a = 255`).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an RGBA color with explicit alpha.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Converts to [`tiny_skia::Color`].
    pub(crate) fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

/// Visual theme for Push 3 UI widgets (8 encoder columns × `120 px` = `960 px`).
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Main screen background.
    pub background: Color,
    /// Elevated card / column surface.
    pub surface: Color,
    /// Subtle divider & inactive track color.
    pub border: Color,
    /// Primary crisp white text.
    pub text_primary: Color,
    /// Muted secondary label text.
    pub text_muted: Color,
    /// Highlighted selection background.
    pub selection_bg: Color,
    /// Default primary accent (warm Ableton amber/cyan).
    pub accent: Color,
    /// 8 distinct per-column accents matching hardware aesthetics.
    pub column_accents: [Color; 8],
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: Color::rgb(16, 17, 22),
            surface: Color::rgb(28, 30, 38),
            border: Color::rgb(54, 58, 72),
            text_primary: Color::rgb(242, 244, 248),
            text_muted: Color::rgb(148, 154, 172),
            selection_bg: Color::rgb(46, 52, 70),
            accent: Color::rgb(255, 168, 42),
            column_accents: [
                Color::rgb(255, 118, 64),  // Col 0: Orange
                Color::rgb(255, 198, 64),  // Col 1: Amber
                Color::rgb(96, 220, 128),  // Col 2: Mint Green
                Color::rgb(64, 212, 228),  // Col 3: Cyan
                Color::rgb(92, 164, 255),  // Col 4: Sky Blue
                Color::rgb(168, 124, 255), // Col 5: Violet
                Color::rgb(244, 108, 196), // Col 6: Magenta
                Color::rgb(255, 92, 108),  // Col 7: Coral Red
            ],
        }
    }
}
