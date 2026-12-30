//! Typed error definitions for `push3-core`.

use thiserror::Error;

/// Errors returned by `libpush3` protocol and transport operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Push3Error {
    /// Source RGBA framebuffer length did not match `960 * 160 * 4` (`614,400` bytes).
    #[error("invalid RGBA framebuffer length: expected {expected} bytes, got {actual}")]
    InvalidRgbaBufferLength {
        /// Expected byte length (`614,400`).
        expected: usize,
        /// Actual byte length provided by caller.
        actual: usize,
    },

    /// Destination wire payload buffer length did not match `327,680` bytes.
    #[error("invalid wire payload buffer length: expected {expected} bytes, got {actual}")]
    InvalidWireBufferLength {
        /// Expected byte length (`327,680`).
        expected: usize,
        /// Actual byte length provided by caller.
        actual: usize,
    },

    /// Malformed or unrecognized `SysEx` message.
    #[error("invalid SysEx message: {0}")]
    InvalidSysEx(&'static str),

    /// Ableton Push 3 hardware was not detected.
    #[error("Ableton Push 3 Controller not found (VID 0x2982, PID 0x1969)")]
    DeviceNotFound,

    /// Device interface or MIDI port is exclusively held by another process (e.g., Ableton Live).
    #[error("Ableton Push 3 interface is busy (exclusively held by another application)")]
    DeviceBusy,

    /// Transport I/O error.
    #[error("transport I/O error: {0}")]
    TransportIo(String),
}
