//! Push 3 `960x160` USB display wire encoding (`REQ-LIB-010`, `REQ-LIB-011`).
//!
//! Converts standard `960x160` `RGBA8888` framebuffers (`614,400` bytes) into the verified
//! Push 3 wire format:
//! - Discrete 16-byte sync header (`FF CC AA 88 00 ... 00`)
//! - `160` scanlines × `2,048`-byte stride (`1,920` active `BGR565` pixel bytes + `128` zero pad bytes)
//! - Repeating 4-byte XOR mask (`0xE7, 0xF3, 0xE7, 0xFF`) applied across all `327,680` payload bytes.

use crate::constants::{
    DISPLAY_WIDTH, DISPLAY_XOR_MASK, FRAME_HEADER, FRAME_HEADER_BYTES, RGBA_FRAME_BYTES,
    WIRE_ACTIVE_LINE_BYTES, WIRE_FRAME_PAYLOAD_BYTES, WIRE_LINE_STRIDE_BYTES,
};
use crate::error::Push3Error;

/// Packs 8-bit `(r, g, b)` channels into Push 3 little-endian 16-bit `BGR565`:
/// - Bits `0..=4`: Red (5 bits)
/// - Bits `5..=10`: Green (6 bits)
/// - Bits `11..=15`: Blue (5 bits)
///
/// # Example
/// ```
/// use push3_core::pack_bgr565;
///
/// assert_eq!(pack_bgr565(255, 0, 0), 0x001F); // Pure Red
/// assert_eq!(pack_bgr565(0, 255, 0), 0x07E0); // Pure Green
/// assert_eq!(pack_bgr565(0, 0, 255), 0xF800); // Pure Blue
/// ```
#[inline]
pub const fn pack_bgr565(r: u8, g: u8, b: u8) -> u16 {
    let r5 = (r as u16) >> 3;
    let g6 = (g as u16) >> 2;
    let b5 = (b as u16) >> 3;
    (b5 << 11) | (g6 << 5) | r5
}

/// Encodes a `960x160` `RGBA8888` source buffer (`614,400` bytes) into a pre-allocated Push 3
/// USB wire payload buffer (`327,680` bytes = `160` rows × `2,048`-byte stride) with the
/// 4-byte repeating XOR mask (`0xE7, 0xF3, 0xE7, 0xFF`) applied.
///
/// Performs **zero heap allocations**.
///
/// # Errors
/// Returns [`Push3Error::InvalidRgbaBufferLength`] if `rgba.len() != 614_400`, or
/// [`Push3Error::InvalidWireBufferLength`] if `out_wire.len() != 327_680`.
pub fn encode_rgba_frame_into(rgba: &[u8], out_wire: &mut [u8]) -> Result<(), Push3Error> {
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

    for (src_row, dst_row) in rgba.as_chunks::<{ DISPLAY_WIDTH * 4 }>().0.iter().zip(
        out_wire
            .as_chunks_mut::<WIRE_LINE_STRIDE_BYTES>()
            .0
            .iter_mut(),
    ) {
        // Pack 960 active pixels (1,920 bytes) and apply repeating 4-byte XOR mask.
        for (x, (px, dst_px)) in src_row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(
                dst_row[..WIRE_ACTIVE_LINE_BYTES]
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut(),
            )
            .enumerate()
        {
            let [lo, hi] = pack_bgr565(px[0], px[1], px[2]).to_le_bytes();
            let offset = x * 2;
            dst_px[0] = lo ^ DISPLAY_XOR_MASK[offset & 3];
            dst_px[1] = hi ^ DISPLAY_XOR_MASK[(offset + 1) & 3];
        }

        // Pad remaining 128 bytes of the 2,048-byte stride with 0x00 ^ XOR_MASK.
        for (i, dst_pad) in dst_row[WIRE_ACTIVE_LINE_BYTES..].iter_mut().enumerate() {
            let offset = WIRE_ACTIVE_LINE_BYTES + i;
            *dst_pad = DISPLAY_XOR_MASK[offset & 3];
        }
    }

    Ok(())
}

/// Reusable, pre-allocated Push 3 wire frame buffer (`327,680` bytes) for zero-allocation 60 fps streaming.
///
/// # Example
/// ```
/// use push3_core::{DisplayWireFrame, constants::RGBA_FRAME_BYTES};
///
/// let rgba = vec![0u8; RGBA_FRAME_BYTES];
/// let mut frame = DisplayWireFrame::new();
/// frame.encode_rgba(&rgba).unwrap();
///
/// // Send frame.header() as a discrete 16-byte USB bulk transfer, then frame.payload().
/// assert_eq!(&frame.header()[..4], &[0xFF, 0xCC, 0xAA, 0x88]);
/// assert_eq!(frame.payload().len(), 327_680);
/// ```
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
    /// Allocates a zeroed wire payload buffer of `327,680` bytes.
    pub fn new() -> Self {
        Self {
            payload: vec![0u8; WIRE_FRAME_PAYLOAD_BYTES],
        }
    }

    /// Encodes a `960x160` `RGBA8888` frame directly into this reusable buffer.
    ///
    /// # Errors
    /// Returns [`Push3Error::InvalidRgbaBufferLength`] if `rgba.len() != 614_400`.
    pub fn encode_rgba(&mut self, rgba: &[u8]) -> Result<(), Push3Error> {
        encode_rgba_frame_into(rgba, &mut self.payload)
    }

    /// Returns the mandatory 16-byte Push 3 USB frame sync header (`FF CC AA 88 ...`).
    pub const fn header(&self) -> &'static [u8; FRAME_HEADER_BYTES] {
        &FRAME_HEADER
    }

    /// Returns the encoded `327,680`-byte USB bulk payload slice.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{DISPLAY_HEIGHT, WIRE_LINE_PADDING_BYTES};
    use proptest::prelude::*;

    /// Verifies `REQ-LIB-011`: Exact bit layout for pure R, G, B, White, Black in BGR565.
    #[test]
    fn pack_bgr565_primary_colors() {
        assert_eq!(pack_bgr565(0, 0, 0), 0x0000);
        assert_eq!(pack_bgr565(255, 0, 0), 0x001F);
        assert_eq!(pack_bgr565(0, 255, 0), 0x07E0);
        assert_eq!(pack_bgr565(0, 0, 255), 0xF800);
        assert_eq!(pack_bgr565(255, 255, 255), 0xFFFF);
    }

    /// Verifies `REQ-LIB-010`: Buffer length validation rejects malformed sizes cleanly.
    #[test]
    fn encode_rejects_wrong_buffer_lengths() {
        let small_rgba = vec![0u8; 100];
        let mut wire = vec![0u8; WIRE_FRAME_PAYLOAD_BYTES];
        assert_eq!(
            encode_rgba_frame_into(&small_rgba, &mut wire),
            Err(Push3Error::InvalidRgbaBufferLength {
                expected: RGBA_FRAME_BYTES,
                actual: 100,
            })
        );

        let full_rgba = vec![0u8; RGBA_FRAME_BYTES];
        let mut small_wire = vec![0u8; 1024];
        assert_eq!(
            encode_rgba_frame_into(&full_rgba, &mut small_wire),
            Err(Push3Error::InvalidWireBufferLength {
                expected: WIRE_FRAME_PAYLOAD_BYTES,
                actual: 1024,
            })
        );
    }

    /// Verifies `REQ-LIB-011`: Black frame encodes purely to repeating XOR mask across all 327,680 bytes.
    #[test]
    fn black_frame_and_stride_padding_match_xor_mask() {
        let rgba = vec![0u8; RGBA_FRAME_BYTES];
        let mut frame = DisplayWireFrame::default();
        frame.encode_rgba(&rgba).unwrap();

        assert_eq!(&frame.header()[..4], &[0xFF, 0xCC, 0xAA, 0x88]);
        assert_eq!(&frame.header()[4..], &[0u8; 12]);

        let wire = frame.payload();
        assert_eq!(wire.len(), 327_680);
        for (i, &byte) in wire.iter().enumerate() {
            assert_eq!(byte, DISPLAY_XOR_MASK[i & 3], "mismatch at byte {i}");
        }
    }

    /// Verifies `REQ-LIB-011`: Active pixel XOR un-masking round-trips to exact BGR565 value
    /// and trailing 128-byte stride padding unmasks to all zeroes on every row.
    #[test]
    fn encoded_pixels_unmask_to_expected_bgr565_and_stride_padding() {
        let mut rgba = vec![0u8; RGBA_FRAME_BYTES];
        // Top-left (0, 0) = Pure Red -> 0x001F
        rgba[0] = 255;
        rgba[3] = 255;
        // Center (480, 80) = Pure Green -> 0x07E0
        let mid_px = (80 * DISPLAY_WIDTH + 480) * 4;
        rgba[mid_px + 1] = 255;
        rgba[mid_px + 3] = 255;
        // Bottom-right (959, 159) = Pure Blue -> 0xF800
        let last_px = (159 * DISPLAY_WIDTH + 959) * 4;
        rgba[last_px + 2] = 255;
        rgba[last_px + 3] = 255;

        let mut frame = DisplayWireFrame::new();
        frame.encode_rgba(&rgba).unwrap();
        let wire = frame.payload();

        let unmask_u16 = |row: usize, x: usize| -> u16 {
            let base = row * WIRE_LINE_STRIDE_BYTES;
            let offset = x * 2;
            let lo = wire[base + offset] ^ DISPLAY_XOR_MASK[offset & 3];
            let hi = wire[base + offset + 1] ^ DISPLAY_XOR_MASK[(offset + 1) & 3];
            u16::from_le_bytes([lo, hi])
        };

        assert_eq!(unmask_u16(0, 0), 0x001F);
        assert_eq!(unmask_u16(80, 480), 0x07E0);
        assert_eq!(unmask_u16(159, 959), 0xF800);

        for row in 0..DISPLAY_HEIGHT {
            let row_base = row * WIRE_LINE_STRIDE_BYTES;
            for pad in 0..WIRE_LINE_PADDING_BYTES {
                let offset = WIRE_ACTIVE_LINE_BYTES + pad;
                assert_eq!(wire[row_base + offset] ^ DISPLAY_XOR_MASK[offset & 3], 0);
            }
        }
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
