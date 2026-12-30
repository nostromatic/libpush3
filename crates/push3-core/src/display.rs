//! Push 3 `960x160` display wire encoding (`REQ-LIB-010`, `REQ-LIB-011`) and M0 test patterns.

use crate::constants::{
    DISPLAY_HEIGHT, DISPLAY_WIDTH, DISPLAY_XOR_MASK, FRAME_HEADER_BYTES, FRAME_HEADER_EFCD,
    FRAME_HEADER_FFCC, RGBA_FRAME_BYTES, WIRE_FRAME_PAYLOAD_BYTES, WIRE_LINE_STRIDE_BYTES,
};
use crate::error::Push3Error;

/// 16-bit pixel channel layout used when packing RGB888 to 5-6-5 wire format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PixelOrder {
    /// Push 2/3 standard: `BBBBB_GGGGGG_RRRRR` (little-endian 16-bit: R in bits 0..5, G in 5..11, B in 11..16).
    #[default]
    Bgr565,
    /// Diagnostic alternative: `RRRRR_GGGGGG_BBBBB` (B in bits 0..5, G in 5..11, R in 11..16).
    Rgb565,
}

/// 16-byte USB display frame header variant (verified empirically in M0 via `push3-probe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameHeaderVariant {
    /// `FF CC AA 88 00 ... 00` (Push Interface spec).
    #[default]
    Ffcc,
    /// `EF CD AB 89 00 ... 00` (alternative reference header).
    Efcd,
}

impl FrameHeaderVariant {
    /// Returns the 16-byte USB header slice for this variant.
    pub const fn bytes(self) -> &'static [u8; FRAME_HEADER_BYTES] {
        match self {
            Self::Ffcc => &FRAME_HEADER_FFCC,
            Self::Efcd => &FRAME_HEADER_EFCD,
        }
    }
}

/// Packs 8-bit `(r, g, b)` channels into Push 3 little-endian 16-bit `BGR565`:
/// - Bits `0..=4`: Red (5 bits)
/// - Bits `5..=10`: Green (6 bits)
/// - Bits `11..=15`: Blue (5 bits)
#[inline]
pub const fn pack_bgr565(r: u8, g: u8, b: u8) -> u16 {
    let r5 = (r as u16) >> 3;
    let g6 = (g as u16) >> 2;
    let b5 = (b as u16) >> 3;
    (b5 << 11) | (g6 << 5) | r5
}

/// Packs 8-bit `(r, g, b)` channels into standard 16-bit `RGB565` (for M0 channel-order diagnostics):
/// - Bits `0..=4`: Blue (5 bits)
/// - Bits `5..=10`: Green (6 bits)
/// - Bits `11..=15`: Red (5 bits)
#[inline]
pub const fn pack_rgb565(r: u8, g: u8, b: u8) -> u16 {
    let r5 = (r as u16) >> 3;
    let g6 = (g as u16) >> 2;
    let b5 = (b as u16) >> 3;
    (r5 << 11) | (g6 << 5) | b5
}

/// Encodes a `960x160` RGBA8888 source buffer (`614,400` bytes) into a pre-allocated Push 3
/// USB wire payload buffer (`327,680` bytes = `160` rows x `2048`-byte stride) with the
/// 4-byte repeating XOR mask (`0xE7, 0xF3, 0xE7, 0xFF`) applied.
///
/// Implements `REQ-LIB-010` and `REQ-LIB-011` with zero heap allocations.
///
/// # Errors
/// Returns [`Push3Error::InvalidRgbaBufferLength`] if `rgba.len() != 614_400`, or
/// [`Push3Error::InvalidWireBufferLength`] if `out_wire.len() != 327_680`.
pub fn encode_rgba_frame_into(
    rgba: &[u8],
    out_wire: &mut [u8],
    pixel_order: PixelOrder,
) -> Result<(), Push3Error> {
    if rgba.len() != RGBA_FRAME_BYTES {
        return Err(Push3Error::InvalidRgbaBufferLength {
            expected: RGBA_FRAME_BYTES,
            actual: rgba.len(),
        });
    }
    if out_wire.len() != WIRE_FRAME_PAYLOAD_BYTES {
        return Err(Push3Error::InvalidWireBufferLength {
            expected: WIRE_FRAME_PAYLOAD_BYTES,
            actual: out_wire.len(),
        });
    }

    for y in 0..DISPLAY_HEIGHT {
        let src_row_start = y * DISPLAY_WIDTH * 4;
        let dst_row_start = y * WIRE_LINE_STRIDE_BYTES;

        // Pack 960 active pixels (1920 bytes) and apply repeating 4-byte XOR mask.
        for x in 0..DISPLAY_WIDTH {
            let src_idx = src_row_start + x * 4;
            let r = rgba[src_idx];
            let g = rgba[src_idx + 1];
            let b = rgba[src_idx + 2];

            let packed = match pixel_order {
                PixelOrder::Bgr565 => pack_bgr565(r, g, b),
                PixelOrder::Rgb565 => pack_rgb565(r, g, b),
            };
            let [lo, hi] = packed.to_le_bytes();

            let line_byte_offset = x * 2;
            let dst_idx = dst_row_start + line_byte_offset;
            out_wire[dst_idx] = lo ^ DISPLAY_XOR_MASK[line_byte_offset & 3];
            out_wire[dst_idx + 1] = hi ^ DISPLAY_XOR_MASK[(line_byte_offset + 1) & 3];
        }

        // Pad remaining 128 bytes of the 2048-byte stride with 0x00 ^ XOR_MASK.
        for pad_offset in (DISPLAY_WIDTH * 2)..WIRE_LINE_STRIDE_BYTES {
            out_wire[dst_row_start + pad_offset] = DISPLAY_XOR_MASK[pad_offset & 3];
        }
    }

    Ok(())
}

/// Reusable, heap-allocated Push 3 wire payload buffer (`327,680` bytes) to avoid per-frame allocations.
#[derive(Debug, Clone)]
pub struct DisplayWireFrame {
    payload: Vec<u8>,
}

impl Default for DisplayWireFrame {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayWireFrame {
    /// Allocates a blank wire payload buffer of `327,680` bytes.
    pub fn new() -> Self {
        Self {
            payload: vec![0u8; WIRE_FRAME_PAYLOAD_BYTES],
        }
    }

    /// Encodes an RGBA8888 frame directly into this buffer.
    ///
    /// # Errors
    /// Returns [`Push3Error::InvalidRgbaBufferLength`] if `rgba.len() != 614_400`.
    pub fn encode_rgba(&mut self, rgba: &[u8], pixel_order: PixelOrder) -> Result<(), Push3Error> {
        encode_rgba_frame_into(rgba, &mut self.payload, pixel_order)
    }

    /// Returns the encoded `327,680`-byte USB bulk payload slice.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

/// Generates an M0 diagnostic `960x160` RGBA8888 color-bar test frame:
/// - 8 vertical columns matching Push 3's 8 encoder columns (120 px each):
///   `RED | GREEN | BLUE | CYAN | MAGENTA | YELLOW | WHITE | DARK GRAY`
/// - Crisp 4 px white border around the entire `960x160` screen to detect any stride/alignment skew
/// - Animated vertical sweep line at `phase_x` (`0..960`) to confirm live 60 fps streaming
pub fn generate_color_bars_rgba(phase_x: usize) -> Vec<u8> {
    const COLORS: [[u8; 3]; 8] = [
        [255, 0, 0],     // Col 0: Pure Red (verifies R channel)
        [0, 255, 0],     // Col 1: Pure Green (verifies G channel)
        [0, 0, 255],     // Col 2: Pure Blue (verifies B channel)
        [0, 255, 255],   // Col 3: Cyan
        [255, 0, 255],   // Col 4: Magenta
        [255, 255, 0],   // Col 5: Yellow
        [255, 255, 255], // Col 6: White
        [32, 32, 40],    // Col 7: Dark Gray
    ];

    let mut rgba = vec![0u8; RGBA_FRAME_BYTES];
    let sweep = phase_x % DISPLAY_WIDTH;

    for y in 0..DISPLAY_HEIGHT {
        let is_border_y = !(4..DISPLAY_HEIGHT - 4).contains(&y);
        for x in 0..DISPLAY_WIDTH {
            let is_border_x = !(4..DISPLAY_WIDTH - 4).contains(&x);
            let col = (x / 120).min(7);
            let is_col_divider = x % 120 == 0;
            let is_sweep = x.abs_diff(sweep) < 3;

            let [r, g, b] = if is_border_x || is_border_y || is_sweep {
                [255, 255, 255]
            } else if is_col_divider {
                [0, 0, 0]
            } else {
                COLORS[col]
            };

            let idx = (y * DISPLAY_WIDTH + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }

    rgba
}

/// Generates an M0 diagnostic `960x160` checkerboard RGBA8888 pattern (20x20 px tiles).
pub fn generate_checkerboard_rgba(phase: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; RGBA_FRAME_BYTES];
    let shift = phase % 40;

    for y in 0..DISPLAY_HEIGHT {
        for x in 0..DISPLAY_WIDTH {
            let tile = (((x + shift) / 20) + (y / 20)) % 2 == 0;
            let v = if tile { 240 } else { 20 };
            let idx = (y * DISPLAY_WIDTH + x) * 4;
            rgba[idx] = v;
            rgba[idx + 1] = v;
            rgba[idx + 2] = v;
            rgba[idx + 3] = 255;
        }
    }

    rgba
}

/// Generates a smooth animated horizontal RGB gradient for 60 fps fluidity verification.
pub fn generate_gradient_rgba(phase: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; RGBA_FRAME_BYTES];
    for y in 0..DISPLAY_HEIGHT {
        let g = ((y * 255) / (DISPLAY_HEIGHT - 1)) as u8;
        for x in 0..DISPLAY_WIDTH {
            let r = (((x + phase) % DISPLAY_WIDTH) * 255 / (DISPLAY_WIDTH - 1)) as u8;
            let b = 255 - r;
            let idx = (y * DISPLAY_WIDTH + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{WIRE_ACTIVE_LINE_BYTES, WIRE_LINE_PADDING_BYTES};
    use proptest::prelude::*;

    /// Verifies `REQ-LIB-011`: Exact bit layout for pure R, G, B, White, Black in BGR565.
    #[test]
    fn pack_bgr565_primary_colors() {
        assert_eq!(pack_bgr565(0, 0, 0), 0x0000);
        assert_eq!(pack_bgr565(255, 0, 0), 0x001F); // 5-bit red in low bits
        assert_eq!(pack_bgr565(0, 255, 0), 0x07E0); // 6-bit green in middle bits
        assert_eq!(pack_bgr565(0, 0, 255), 0xF800); // 5-bit blue in high bits
        assert_eq!(pack_bgr565(255, 255, 255), 0xFFFF);
    }

    /// Verifies `REQ-LIB-010`: Buffer length validation rejects malformed sizes cleanly.
    #[test]
    fn encode_rejects_wrong_buffer_lengths() {
        let small_rgba = vec![0u8; 100];
        let mut wire = vec![0u8; WIRE_FRAME_PAYLOAD_BYTES];
        assert_eq!(
            encode_rgba_frame_into(&small_rgba, &mut wire, PixelOrder::Bgr565),
            Err(Push3Error::InvalidRgbaBufferLength {
                expected: RGBA_FRAME_BYTES,
                actual: 100,
            })
        );

        let full_rgba = vec![0u8; RGBA_FRAME_BYTES];
        let mut small_wire = vec![0u8; 1024];
        assert_eq!(
            encode_rgba_frame_into(&full_rgba, &mut small_wire, PixelOrder::Bgr565),
            Err(Push3Error::InvalidWireBufferLength {
                expected: WIRE_FRAME_PAYLOAD_BYTES,
                actual: 1024,
            })
        );
    }

    /// Verifies `REQ-LIB-011`: Black frame encodes purely to repeating XOR mask across all 327,680 bytes,
    /// and trailing 128-byte stride padding matches XOR mask on every row.
    #[test]
    fn black_frame_and_stride_padding_match_xor_mask() {
        let rgba = vec![0u8; RGBA_FRAME_BYTES];
        let mut frame = DisplayWireFrame::new();
        frame.encode_rgba(&rgba, PixelOrder::Bgr565).unwrap();

        let wire = frame.payload();
        assert_eq!(wire.len(), 327_680);

        for (i, &byte) in wire.iter().enumerate() {
            assert_eq!(byte, DISPLAY_XOR_MASK[i & 3], "mismatch at byte {i}");
        }
    }

    /// Verifies `REQ-LIB-011`: Active pixel XOR un-masking round-trips to exact BGR565 value
    /// and row padding remains pure zero before XOR.
    #[test]
    fn encoded_pixels_unmask_to_expected_bgr565_and_stride_padding() {
        let mut rgba = vec![0u8; RGBA_FRAME_BYTES];
        // Pixel (0, 0) = Pure Red -> 0x001F -> LE [0x1F, 0x00]
        rgba[0] = 255;
        rgba[3] = 255;
        // Pixel (959, 159) (bottom-right) = Pure Blue -> 0xF800 -> LE [0x00, 0xF8]
        let last_px = (159 * DISPLAY_WIDTH + 959) * 4;
        rgba[last_px + 2] = 255;
        rgba[last_px + 3] = 255;

        let mut frame = DisplayWireFrame::new();
        frame.encode_rgba(&rgba, PixelOrder::Bgr565).unwrap();
        let wire = frame.payload();

        let first_lo = wire[0] ^ DISPLAY_XOR_MASK[0];
        let first_hi = wire[1] ^ DISPLAY_XOR_MASK[1];
        assert_eq!(u16::from_le_bytes([first_lo, first_hi]), 0x001F);

        let last_row = 159 * WIRE_LINE_STRIDE_BYTES;
        let last_offset = 959 * 2;
        let last_lo = wire[last_row + last_offset] ^ DISPLAY_XOR_MASK[last_offset & 3];
        let last_hi = wire[last_row + last_offset + 1] ^ DISPLAY_XOR_MASK[(last_offset + 1) & 3];
        assert_eq!(u16::from_le_bytes([last_lo, last_hi]), 0xF800);

        // Verify 128-byte trailing padding on row 159 unmasks to all zeroes
        for pad in 0..WIRE_LINE_PADDING_BYTES {
            let offset = WIRE_ACTIVE_LINE_BYTES + pad;
            assert_eq!(wire[last_row + offset] ^ DISPLAY_XOR_MASK[offset & 3], 0);
        }
    }

    #[test]
    fn header_variants_have_expected_magic_bytes() {
        assert_eq!(
            &FrameHeaderVariant::Ffcc.bytes()[..4],
            &[0xFF, 0xCC, 0xAA, 0x88]
        );
        assert_eq!(&FrameHeaderVariant::Ffcc.bytes()[4..], &[0u8; 12]);
        assert_eq!(
            &FrameHeaderVariant::Efcd.bytes()[..4],
            &[0xEF, 0xCD, 0xAB, 0x89]
        );
        assert_eq!(&FrameHeaderVariant::Efcd.bytes()[4..], &[0u8; 12]);
    }

    #[test]
    fn test_pattern_generators_produce_valid_rgba_buffers() {
        assert_eq!(generate_color_bars_rgba(0).len(), RGBA_FRAME_BYTES);
        assert_eq!(generate_checkerboard_rgba(5).len(), RGBA_FRAME_BYTES);
        assert_eq!(generate_gradient_rgba(42).len(), RGBA_FRAME_BYTES);
    }

    proptest! {
        /// Property test (`REQ-LIB-011`): BGR565 packing preserves top 5/6/5 MSBs for every RGB triple.
        #[test]
        fn prop_pack_bgr565_preserves_channel_msbs(r in any::<u8>(), g in any::<u8>(), b in any::<u8>()) {
            let packed = pack_bgr565(r, g, b);
            prop_assert_eq!((packed & 0x001F) as u8, r >> 3);
            prop_assert_eq!(((packed >> 5) & 0x003F) as u8, g >> 2);
            prop_assert_eq!(((packed >> 11) & 0x001F) as u8, b >> 3);
        }
    }
}
