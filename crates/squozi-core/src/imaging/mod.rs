//! Pure-Rust 5-in / 3-out imaging pipeline (`JPEG`, `PNG`, `WebP`, `BMP`, `HEIC` -> `JPEG`, `PNG`, `WebP`).

pub mod decode;
pub mod detect;
pub mod encode;
pub mod metadata;

use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::CoreError;
use crate::presets::{CompressionSettings, ExecutionMode, InputFormat, TargetFormat};

pub use decode::decode_image;
pub use detect::detect_format;
pub use encode::{encode_image, flatten_rgba_to_rgb};
pub use metadata::{
    RawMetadata, extract_metadata, inject_metadata, normalize_exif_orientation, process_metadata,
    read_exif_orientation, strip_exif_prefix, strip_gps_from_exif, strip_gps_from_xmp,
};

/// Canonical 8-bit pixel buffer produced by [`decode_image`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PixelBuffer {
    /// Tightly packed 8-bit RGB (`width * height * 3` bytes).
    Rgb8(Vec<u8>),
    /// Tightly packed 8-bit RGBA (`width * height * 4` bytes).
    Rgba8(Vec<u8>),
}

impl PixelBuffer {
    /// Returns the raw underlying byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Rgb8(v) | Self::Rgba8(v) => v.as_slice(),
        }
    }
}

/// Canonical upright decoded image ready for encoding or preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub pixels: PixelBuffer,
    pub format: InputFormat,
    pub has_alpha: bool,
    pub metadata: RawMetadata,
}

/// Result of compressing an image through the 3-format output pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionOutput {
    pub bytes: Vec<u8>,
    pub input_format: InputFormat,
    pub output_format: TargetFormat,
    pub width: u32,
    pub height: u32,
    pub format_changed: bool,
}

/// Checks an optional cooperative cancellation token and returns [`CoreError::Cancelled`] if set.
#[inline]
pub fn check_cancelled(cancel: Option<&AtomicBool>) -> Result<(), CoreError> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(CoreError::Cancelled)
    } else {
        Ok(())
    }
}

/// Full end-to-end compression entry point: detect -> decode -> normalize -> encode -> optimize -> metadata inject.
pub fn compress_bytes(
    bytes: &[u8],
    settings: &CompressionSettings,
    mode: ExecutionMode,
    cancel: Option<&AtomicBool>,
) -> Result<CompressionOutput, CoreError> {
    check_cancelled(cancel)?;
    let decoded = decode_image(bytes, cancel)?;
    encode_image(&decoded, settings, mode, cancel)
}
