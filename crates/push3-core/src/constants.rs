//! Hardware and wire-protocol constants for the Ableton Push 3 Controller.
//!
//! Every constant in this module was empirically verified against a physical
//! Ableton Push 3 Controller (Firmware `v1.0 build 91`, Windows `WINUSB`) in Milestone M0.
//! See `docs/research/prior-art-and-protocol.md` for full hardware capture traces.

/// Ableton AG USB Vendor ID (`0x2982`).
pub const ABLETON_VID: u16 = 0x2982;

/// Ableton Push 3 (Controller Mode) USB Product ID (`0x1969`).
pub const PUSH3_PID: u16 = 0x1969;

/// Push 3 USB Display composite interface index (`MI_00`, `Ableton Push 3 Display`).
pub const DISPLAY_INTERFACE_INDEX: u8 = 0;

/// Push 3 USB Display Bulk OUT endpoint address (`0x01`, `max_packet_size = 512`).
pub const DISPLAY_BULK_OUT_ENDPOINT: u8 = 0x01;

/// Native Push 3 LCD width in pixels.
pub const DISPLAY_WIDTH: usize = 960;

/// Native Push 3 LCD height in pixels.
pub const DISPLAY_HEIGHT: usize = 160;

/// Bytes per pixel in RGBA8888 source buffers.
pub const RGBA_BYTES_PER_PIXEL: usize = 4;

/// Expected byte length of an RGBA8888 source framebuffer (`960 * 160 * 4 = 614,400`).
pub const RGBA_FRAME_BYTES: usize = DISPLAY_WIDTH * DISPLAY_HEIGHT * RGBA_BYTES_PER_PIXEL;

/// Bytes per pixel on the Push 3 USB wire (16-bit `BGR565`).
pub const WIRE_BYTES_PER_PIXEL: usize = 2;

/// Active pixel bytes per horizontal scanline (`960 * 2 = 1,920`).
pub const WIRE_ACTIVE_LINE_BYTES: usize = DISPLAY_WIDTH * WIRE_BYTES_PER_PIXEL;

/// Padded scanline stride in bytes on the USB wire (`2,048` = `1,920` active + `128` padding).
pub const WIRE_LINE_STRIDE_BYTES: usize = 2048;

/// Trailing zero-padding bytes at the end of every scanline (`128` bytes).
pub const WIRE_LINE_PADDING_BYTES: usize = WIRE_LINE_STRIDE_BYTES - WIRE_ACTIVE_LINE_BYTES;

/// Total payload bytes per full Push 3 display frame (`160 * 2048 = 327,680`).
pub const WIRE_FRAME_PAYLOAD_BYTES: usize = DISPLAY_HEIGHT * WIRE_LINE_STRIDE_BYTES;

/// Mandatory 16-byte display frame header length.
pub const FRAME_HEADER_BYTES: usize = 16;

/// Verified Push 3 Display 16-byte frame sync header (`FF CC AA 88` + 12 zero bytes).
///
/// **Framing requirement:** Must be transmitted as a discrete 16-byte USB bulk short packet
/// before the `327,680`-byte pixel payload transfer(s).
pub const FRAME_HEADER: [u8; FRAME_HEADER_BYTES] = [
    0xFF, 0xCC, 0xAA, 0x88, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Repeating 4-byte XOR signal-shaping mask applied to every 32-bit word of pixel payload.
pub const DISPLAY_XOR_MASK: [u8; 4] = [0xE7, 0xF3, 0xE7, 0xFF];

/// Ableton Push `SysEx` prefix: `F0` (Start), `00 21 1D` (Ableton ID), `01 01` (Push family/model).
pub const ABLETON_SYSEX_PREFIX: [u8; 6] = [0xF0, 0x00, 0x21, 0x1D, 0x01, 0x01];

/// `SysEx` end-of-exclusive terminator byte.
pub const SYSEX_END: u8 = 0xF7;

/// First MIDI note number of the 8x8 pad grid (bottom-left pad `(0, 0)` = Note `36`).
pub const PAD_NOTE_MIN: u8 = 36;

/// Last MIDI note number of the 8x8 pad grid (top-right pad `(7, 7)` = Note `99`).
pub const PAD_NOTE_MAX: u8 = 99;
