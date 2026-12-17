//! Strict magic-byte format detection for the 5 supported input formats.
//!
//! Never trusts file extensions. Gracefully rejects 0-byte, truncated, or unsupported inputs
//! with typed [`CoreError`] variants and zero panics.

use crate::error::CoreError;
use crate::presets::InputFormat;

/// Known HEIC/HEIF ISO BMFF `ftyp` brands (`Brief #02` Section 4.1).
const HEIC_BRANDS: [[u8; 4]; 10] = [
    *b"heic", *b"heix", *b"hevc", *b"hevx", *b"mif1", *b"msf1", *b"heim", *b"heis", *b"hevm",
    *b"hevs",
];

/// Detects the [`InputFormat`] strictly from magic bytes.
///
/// # Errors
/// - [`CoreError::EmptyInput`] for 0-byte slices.
/// - [`CoreError::TruncatedInput`] for buffers too short to contain a valid signature.
/// - [`CoreError::UnsupportedFormat`] for unrecognized or unsupported formats (e.g., GIF, AVIF, PDF).
pub fn detect_format(bytes: &[u8]) -> Result<InputFormat, CoreError> {
    if bytes.is_empty() {
        return Err(CoreError::EmptyInput);
    }

    // PNG: 8-byte signature `89 50 4E 47 0D 0A 1A 0A`.
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok(InputFormat::Png);
    }
    if bytes.len() < 8 && [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A].starts_with(bytes) {
        return Err(CoreError::TruncatedInput);
    }

    // JPEG: SOI + marker prefix `FF D8 FF`.
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(InputFormat::Jpeg);
    }
    if bytes.len() < 3 && [0xFF, 0xD8, 0xFF].starts_with(bytes) {
        return Err(CoreError::TruncatedInput);
    }

    // WebP: `RIFF` + 4-byte size + `WEBP`.
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(InputFormat::Webp);
    }
    if bytes.len() < 12 && (b"RIFF".starts_with(bytes) || bytes.starts_with(b"RIFF")) {
        return Err(CoreError::TruncatedInput);
    }

    // BMP: `BM` + at least 14-byte BITMAPFILEHEADER.
    if bytes.starts_with(b"BM") {
        if bytes.len() < 14 {
            return Err(CoreError::TruncatedInput);
        }
        return Ok(InputFormat::Bmp);
    }
    if bytes == b"B" {
        return Err(CoreError::TruncatedInput);
    }

    // HEIC/HEIF: ISO BMFF `ftyp` box at offset 4..8.
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        if bytes.len() < 12 {
            return Err(CoreError::TruncatedInput);
        }
        let box_size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        // A valid `ftyp` box is at least 16 bytes (size + "ftyp" + major_brand + minor_version),
        // or 12 bytes minimum if major_brand is checked; cap scan to available bytes and 4 KB.
        let scan_end = if box_size == 0 {
            bytes.len().min(4096)
        } else {
            box_size.min(bytes.len()).min(4096)
        };

        let major = [bytes[8], bytes[9], bytes[10], bytes[11]];
        if is_heic_brand(major) {
            return Ok(InputFormat::Heic);
        }

        // Check compatible brands starting at offset 16 (each 4 bytes).
        if scan_end >= 20 {
            let mut offset = 16usize;
            while offset + 4 <= scan_end {
                let brand = [
                    bytes[offset],
                    bytes[offset + 1],
                    bytes[offset + 2],
                    bytes[offset + 3],
                ];
                if is_heic_brand(brand) {
                    return Ok(InputFormat::Heic);
                }
                offset += 4;
            }
        }

        let major_str = String::from_utf8_lossy(&major);
        return Err(CoreError::UnsupportedFormat(format!(
            "ISO BMFF brand '{major_str}' is not supported (expected HEIC/HEIF)"
        )));
    }

    if bytes.len() < 4 {
        return Err(CoreError::TruncatedInput);
    }

    Err(CoreError::UnsupportedFormat(format!(
        "unrecognized file signature {:02X} {:02X} {:02X} {:02X}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )))
}

#[inline]
fn is_heic_brand(brand: [u8; 4]) -> bool {
    HEIC_BRANDS.contains(&brand)
}
