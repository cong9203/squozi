//! Unified 5-format decoder, color/bit-depth normalizer, and physical EXIF Orientation
//! (`1..=8`) pixel transformer.

use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::error::CoreError;
use crate::imaging::detect::detect_format;
use crate::imaging::metadata::{RawMetadata, extract_metadata, read_exif_orientation};
use crate::imaging::{DecodedImage, PixelBuffer, check_cancelled};
use crate::presets::InputFormat;

/// Decodes any of the 5 supported input formats into a canonical upright 8-bit `Rgb8`/`Rgba8`
/// [`DecodedImage`] with extracted raw metadata (`EXIF`, `XMP`, `IPTC`, `ICC`).
pub fn decode_image(bytes: &[u8], cancel: Option<&AtomicBool>) -> Result<DecodedImage, CoreError> {
    check_cancelled(cancel)?;
    let format = detect_format(bytes)?;
    let metadata = extract_metadata(format, bytes);
    check_cancelled(cancel)?;

    let (mut width, mut height, mut pixels) = match format {
        InputFormat::Jpeg => decode_jpeg(bytes)?,
        InputFormat::Png => decode_png(bytes)?,
        InputFormat::Bmp => decode_bmp(bytes)?,
        InputFormat::Webp => decode_webp(bytes)?,
        InputFormat::Heic => decode_heic(bytes)?,
    };

    if width == 0 || height == 0 {
        return Err(CoreError::Decode(
            "decoded image has zero width or height".into(),
        ));
    }

    check_cancelled(cancel)?;

    // Physically normalize EXIF Orientation (1..=8) to upright pixels.
    // Note: `heifer::decode` already applies ISOBMFF `irot`/`imir` transforms to display orientation.
    if format != InputFormat::Heic
        && let Some(exif_bytes) = &metadata.exif
    {
        let orientation = read_exif_orientation(exif_bytes);
        if (2..=8).contains(&orientation) {
            let (new_w, new_h, transformed) =
                apply_exif_orientation(width, height, pixels, orientation)?;
            width = new_w;
            height = new_h;
            pixels = transformed;
        }
    }

    let has_alpha = matches!(pixels, PixelBuffer::Rgba8(_));
    Ok(DecodedImage {
        width,
        height,
        pixels,
        format,
        has_alpha,
        metadata,
    })
}

fn decode_jpeg(bytes: &[u8]) -> Result<(u32, u32, PixelBuffer), CoreError> {
    // `zune-jpeg` natively converts YCbCr, RGB, Grayscale (Luma), Adobe CMYK, and Adobe YCCK
    // directly to 8-bit sRGB when `out_colorspace` is `ColorSpace::RGB`.
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(Cursor::new(bytes), options);
    let pixels = decoder
        .decode()
        .map_err(|e| CoreError::Decode(format!("JPEG decode failed: {e}")))?;
    let info = decoder
        .info()
        .ok_or_else(|| CoreError::Decode("JPEG decoder did not populate image info".into()))?;
    let width = u32::from(info.width);
    let height = u32::from(info.height);
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| CoreError::Decode("JPEG dimensions overflow".into()))?;
    if pixels.len() != expected {
        return Err(CoreError::Decode(format!(
            "JPEG pixel buffer mismatch: got {} bytes, expected {expected}",
            pixels.len()
        )));
    }
    Ok((width, height, PixelBuffer::Rgb8(pixels)))
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32, PixelBuffer), CoreError> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| CoreError::Decode(format!("PNG decode failed: {e}")))?;
    Ok(normalize_dynamic_image(img))
}

fn decode_bmp(bytes: &[u8]) -> Result<(u32, u32, PixelBuffer), CoreError> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Bmp)
        .map_err(|e| CoreError::Decode(format!("BMP decode failed: {e}")))?;
    Ok(normalize_dynamic_image(img))
}

/// Normalizes any `image::DynamicImage` (including 16-bit PNGs, paletted PNGs, Grayscale, LumaA,
/// RGB, RGBA) into canonical 8-bit `Rgb8` or `Rgba8`.
fn normalize_dynamic_image(img: image::DynamicImage) -> (u32, u32, PixelBuffer) {
    let width = img.width();
    let height = img.height();
    if img.color().has_alpha() {
        (width, height, PixelBuffer::Rgba8(img.to_rgba8().into_raw()))
    } else {
        (width, height, PixelBuffer::Rgb8(img.to_rgb8().into_raw()))
    }
}

fn decode_webp(bytes: &[u8]) -> Result<(u32, u32, PixelBuffer), CoreError> {
    let decoded = webp::Decoder::new(bytes)
        .decode()
        .ok_or_else(|| CoreError::Decode("WebP decode failed (corrupt or unsupported)".into()))?;
    let width = decoded.width();
    let height = decoded.height();
    let buf = if decoded.is_alpha() {
        PixelBuffer::Rgba8(decoded.to_vec())
    } else {
        PixelBuffer::Rgb8(decoded.to_vec())
    };
    Ok((width, height, buf))
}

fn decode_heic(bytes: &[u8]) -> Result<(u32, u32, PixelBuffer), CoreError> {
    let decoded =
        heifer::decode(bytes).map_err(|e| CoreError::Decode(format!("HEIC decode failed: {e}")))?;
    let width = decoded.width;
    let height = decoded.height;
    let rgba = decoded.to_rgba8();
    if decoded.has_alpha {
        Ok((width, height, PixelBuffer::Rgba8(rgba)))
    } else {
        let mut rgb = Vec::with_capacity((rgba.len() / 4) * 3);
        for px in rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[0..3]);
        }
        Ok((width, height, PixelBuffer::Rgb8(rgb)))
    }
}

/// Applies physical EXIF Orientation (`2..=8`) pixel transform to an 8-bit `Rgb8`/`Rgba8` buffer.
pub(crate) fn apply_exif_orientation(
    width: u32,
    height: u32,
    pixels: PixelBuffer,
    orientation: u16,
) -> Result<(u32, u32, PixelBuffer), CoreError> {
    if orientation <= 1 || orientation > 8 {
        return Ok((width, height, pixels));
    }

    let (bpp, src) = match &pixels {
        PixelBuffer::Rgb8(v) => (3usize, v.as_slice()),
        PixelBuffer::Rgba8(v) => (4usize, v.as_slice()),
    };

    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(bpp))
        .ok_or_else(|| CoreError::Decode("orientation transform dimensions overflow".into()))?;
    if src.len() != expected {
        return Err(CoreError::Decode(
            "pixel buffer length mismatch before orientation transform".into(),
        ));
    }

    let (new_w, new_h) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut dst = vec![0u8; expected];

    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match orientation {
                2 => (w - 1 - x, y),         // Flip Horizontal
                3 => (w - 1 - x, h - 1 - y), // Rotate 180
                4 => (x, h - 1 - y),         // Flip Vertical
                5 => (y, x),                 // Transpose
                6 => (h - 1 - y, x),         // Rotate 90 CW
                7 => (h - 1 - y, w - 1 - x), // Transverse
                8 => (y, w - 1 - x),         // Rotate 270 CW (90 CCW)
                _ => (x, y),
            };
            let src_idx = (y * w + x) * bpp;
            let dst_idx = (ny * new_w + nx) * bpp;
            dst[dst_idx..dst_idx + bpp].copy_from_slice(&src[src_idx..src_idx + bpp]);
        }
    }

    let out_buf = match pixels {
        PixelBuffer::Rgb8(_) => PixelBuffer::Rgb8(dst),
        PixelBuffer::Rgba8(_) => PixelBuffer::Rgba8(dst),
    };
    Ok((new_w as u32, new_h as u32, out_buf))
}

/// Re-export [`RawMetadata`] helper for callers inspecting decoded metadata.
#[allow(dead_code)]
pub(crate) fn empty_metadata() -> RawMetadata {
    RawMetadata::default()
}
