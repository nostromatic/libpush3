//! Zero-allocation `960x160` RGBA8888 diagnostic test patterns for `push3-probe display`.

use push3_core::constants::{DISPLAY_HEIGHT, DISPLAY_WIDTH, RGBA_FRAME_BYTES};

/// Fills a pre-allocated `960x160` RGBA8888 buffer with 8 encoder-aligned color bars,
/// a 4 px white border, and a moving vertical sweep line at `phase_x`.
pub fn fill_color_bars(rgba: &mut [u8], phase_x: usize) {
    const COLORS: [[u8; 3]; 8] = [
        [255, 0, 0],     // Col 0: Red
        [0, 255, 0],     // Col 1: Green
        [0, 0, 255],     // Col 2: Blue
        [0, 255, 255],   // Col 3: Cyan
        [255, 0, 255],   // Col 4: Magenta
        [255, 255, 0],   // Col 5: Yellow
        [255, 255, 255], // Col 6: White
        [32, 32, 40],    // Col 7: Dark Gray
    ];

    debug_assert_eq!(rgba.len(), RGBA_FRAME_BYTES);

    let sweep = phase_x % DISPLAY_WIDTH;
    for (y, row) in rgba
        .as_chunks_mut::<{ DISPLAY_WIDTH * 4 }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let is_border_y = !(4..DISPLAY_HEIGHT - 4).contains(&y);
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let is_border_x = !(4..DISPLAY_WIDTH - 4).contains(&x);
            let col = (x / 120).min(7);
            let [r, g, b] = if is_border_x || is_border_y || x.abs_diff(sweep) < 3 {
                [255, 255, 255]
            } else if x % 120 == 0 {
                [0, 0, 0]
            } else {
                COLORS[col]
            };
            px.copy_from_slice(&[r, g, b, 255]);
        }
    }
}

/// Fills a pre-allocated `960x160` RGBA8888 buffer with a scrolling 20×20 checkerboard.
pub fn fill_checkerboard(rgba: &mut [u8], phase: usize) {
    debug_assert_eq!(rgba.len(), RGBA_FRAME_BYTES);
    let shift = phase % 40;

    for (y, row) in rgba
        .as_chunks_mut::<{ DISPLAY_WIDTH * 4 }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let ty = y / 20;
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if (((x + shift) / 20) + ty).is_multiple_of(2) {
                240
            } else {
                20
            };
            px.copy_from_slice(&[v, v, v, 255]);
        }
    }
}

/// Fills a pre-allocated `960x160` RGBA8888 buffer with a smooth scrolling RGB gradient.
pub fn fill_gradient(rgba: &mut [u8], phase: usize) {
    debug_assert_eq!(rgba.len(), RGBA_FRAME_BYTES);

    for (y, row) in rgba
        .as_chunks_mut::<{ DISPLAY_WIDTH * 4 }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let g = ((y * 255) / (DISPLAY_HEIGHT - 1)) as u8;
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let r = (((x + phase) % DISPLAY_WIDTH) * 255 / (DISPLAY_WIDTH - 1)) as u8;
            let b = 255 - r;
            px.copy_from_slice(&[r, g, b, 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_fillers_populate_opaque_rgba_pixels() {
        let mut buf = vec![0u8; RGBA_FRAME_BYTES];

        fill_color_bars(&mut buf, 480);
        // Inside column 0 (x=60, y=80) -> pure Red (255, 0, 0, 255)
        let col0 = (80 * DISPLAY_WIDTH + 60) * 4;
        assert_eq!(&buf[col0..col0 + 4], &[255, 0, 0, 255]);
        // Inside column 2 (x=300, y=80) -> pure Blue (0, 0, 255, 255)
        let col2 = (80 * DISPLAY_WIDTH + 300) * 4;
        assert_eq!(&buf[col2..col2 + 4], &[0, 0, 255, 255]);

        fill_checkerboard(&mut buf, 10);
        assert_eq!(buf[3], 255);

        fill_gradient(&mut buf, 25);
        assert_eq!(buf[3], 255);
    }
}
