//! Pixel-buffer helpers bridging plain RGBA data and `gpui-ce` [`RenderImage`]s.
//!
//! `gpui-ce = "=0.3.0"` stores [`RenderImage`] frames as **BGRA** bytes, so every RGBA
//! buffer produced here has its red/blue channels swapped before wrapping.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{
    FilterType as FirFilterType, MulDiv, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use gpui::RenderImage;
use image::imageops::FilterType;
use image::{Frame, RgbaImage};
use squozi_core::{DecodedImage, PixelBuffer, SquoziError};

/// Maximum long-edge dimension for Queue thumbnails (`<= 96px`).
pub const THUMBNAIL_MAX_EDGE: u32 = 96;
/// Maximum long-edge dimension for Live Preview display textures (`<= 2560px`).
pub const PREVIEW_MAX_EDGE: u32 = 2560;

/// Logical Titlebar logo edge length in px.
pub const TITLEBAR_LOGO_LOGICAL_PX: f32 = 24.0;
/// Lanczos3-downscaled source edge length (`2x` for crisp 100%-200% DPI rendering).
const TITLEBAR_LOGO_SOURCE_PX: u32 = 48;

/// Computes aspect-preserving target dimensions bounded by `max_edge` on the long edge.
/// Never upscales images that already fit within `max_edge`, and clamps each side to `>= 1`.
#[must_use]
pub fn compute_bounded_dimensions(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    let w = width.max(1);
    let h = height.max(1);
    let cap = max_edge.max(1);
    let long_edge = w.max(h);
    if long_edge <= cap {
        return (w, h);
    }
    let scale = f64::from(cap) / f64::from(long_edge);
    let new_w = ((f64::from(w) * scale).round() as u32).clamp(1, cap);
    let new_h = ((f64::from(h) * scale).round() as u32).clamp(1, cap);
    (new_w, new_h)
}

/// Converts a [`DecodedImage`] to straight-alpha RGBA8 and downscales it via `fast_image_resize`
/// (with alpha premultiplication when `has_alpha` is true) so its long edge is `<= max_edge`.
pub fn decoded_to_rgba_resized(
    decoded: &DecodedImage,
    max_edge: u32,
    filter: FirFilterType,
) -> Result<(u32, u32, Vec<u8>), SquoziError> {
    let src_w = decoded.width.max(1);
    let src_h = decoded.height.max(1);
    let mut src_rgba = match &decoded.pixels {
        PixelBuffer::Rgba8(buf) => buf.clone(),
        PixelBuffer::Rgb8(buf) => {
            let mut out = Vec::with_capacity((src_w as usize) * (src_h as usize) * 4);
            for rgb in buf.as_chunks::<3>().0 {
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            out
        }
    };

    let expected_len = (src_w as usize)
        .checked_mul(src_h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| SquoziError::Asset("image dimensions overflow".to_string()))?;
    if src_rgba.len() != expected_len {
        return Err(SquoziError::Asset(format!(
            "decoded RGBA length {} does not match {src_w}x{src_h}",
            src_rgba.len()
        )));
    }

    let (dst_w, dst_h) = compute_bounded_dimensions(src_w, src_h, max_edge);
    if dst_w == src_w && dst_h == src_h {
        return Ok((dst_w, dst_h, src_rgba));
    }

    let mut src_img = FirImage::from_vec_u8(src_w, src_h, src_rgba, PixelType::U8x4)
        .map_err(|err| SquoziError::Asset(format!("failed to wrap source image: {err}")))?;

    let mul_div = MulDiv::default();
    if decoded.has_alpha {
        mul_div
            .multiply_alpha_inplace(&mut src_img)
            .map_err(|err| SquoziError::Asset(format!("alpha premultiply failed: {err}")))?;
    }

    let mut dst_img = FirImage::new(dst_w, dst_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(filter));
    resizer
        .resize(&src_img, &mut dst_img, &options)
        .map_err(|err| SquoziError::Asset(format!("fast_image_resize failed: {err}")))?;

    if decoded.has_alpha {
        mul_div
            .divide_alpha_inplace(&mut dst_img)
            .map_err(|err| SquoziError::Asset(format!("alpha unpremultiply failed: {err}")))?;
    }

    src_rgba = dst_img.into_vec();
    Ok((dst_w, dst_h, src_rgba))
}

/// Downscales a [`DecodedImage`] to `<= 96px` using fast alpha-premultiplied `Bilinear`
/// filtering and wraps it into a BGRA [`RenderImage`] for Queue thumbnails.
pub fn decoded_to_thumbnail_render_image(
    decoded: &DecodedImage,
) -> Result<(u32, u32, Arc<RenderImage>), SquoziError> {
    let (w, h, rgba) =
        decoded_to_rgba_resized(decoded, THUMBNAIL_MAX_EDGE, FirFilterType::Bilinear)?;
    let render_img = rgba_to_render_image(w, h, rgba)?;
    Ok((w, h, render_img))
}

/// Downscales a [`DecodedImage`] to `<= 2560px` using crisp `CatmullRom` filtering and wraps
/// it into a BGRA [`RenderImage`] for Live Preview display textures.
pub fn decoded_to_preview_render_image(
    decoded: &DecodedImage,
) -> Result<(u32, u32, Arc<RenderImage>), SquoziError> {
    let (w, h, rgba) =
        decoded_to_rgba_resized(decoded, PREVIEW_MAX_EDGE, FirFilterType::CatmullRom)?;
    let render_img = rgba_to_render_image(w, h, rgba)?;
    Ok((w, h, render_img))
}

/// Wraps straight-alpha RGBA bytes into a GPU-ready BGRA [`RenderImage`].
pub fn rgba_to_render_image(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
) -> Result<Arc<RenderImage>, SquoziError> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
        SquoziError::Asset(format!("pixel buffer does not match {width}x{height}"))
    })?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

fn asset_candidates(relative: &str) -> Vec<PathBuf> {
    let mut candidates = vec![PathBuf::from(relative)];
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(relative),
    );
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(dir.join(relative));
    }
    candidates
}

/// Decodes `assets/icons/squozi.png` and Lanczos3-resamples it to `48x48` for the `24x24`
/// logical Titlebar logo. Returns `None` (never panics) when the file is missing or invalid.
pub fn load_titlebar_logo() -> Option<Arc<RenderImage>> {
    for candidate in asset_candidates("assets/icons/squozi.png") {
        if !candidate.is_file() {
            continue;
        }
        let Ok(decoded) = image::open(&candidate) else {
            continue;
        };
        let resized = decoded
            .resize_exact(
                TITLEBAR_LOGO_SOURCE_PX,
                TITLEBAR_LOGO_SOURCE_PX,
                FilterType::Lanczos3,
            )
            .to_rgba8();
        let (w, h) = (resized.width(), resized.height());
        if let Ok(img) = rgba_to_render_image(w, h, resized.into_raw()) {
            return Some(img);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use squozi_core::{InputFormat, RawMetadata};

    #[test]
    fn rgba_to_render_image_swaps_red_and_blue_to_bgra() {
        // Pure RGBA pixel: R=0x12, G=0x34, B=0x56, A=0xFE
        let render = rgba_to_render_image(1, 1, vec![0x12, 0x34, 0x56, 0xFE])
            .expect("1x1 image should build");
        let bytes = render.as_bytes(0).expect("frame 0 bytes");
        assert_eq!(bytes, &[0x56, 0x34, 0x12, 0xFE]);
    }

    #[test]
    fn bounded_dimensions_preserve_aspect_and_never_upscale() {
        assert_eq!(
            compute_bounded_dimensions(6000, 4000, PREVIEW_MAX_EDGE),
            (2560, 1707)
        );
        assert_eq!(
            compute_bounded_dimensions(4000, 6000, PREVIEW_MAX_EDGE),
            (1707, 2560)
        );
        assert_eq!(
            compute_bounded_dimensions(800, 600, PREVIEW_MAX_EDGE),
            (800, 600)
        );
        assert_eq!(
            compute_bounded_dimensions(1920, 1080, THUMBNAIL_MAX_EDGE),
            (96, 54)
        );
        assert_eq!(
            compute_bounded_dimensions(48, 32, THUMBNAIL_MAX_EDGE),
            (48, 32)
        );
        assert_eq!(
            compute_bounded_dimensions(10000, 10, THUMBNAIL_MAX_EDGE),
            (96, 1)
        );
    }

    #[test]
    fn decoded_to_rgba_resized_downscales_with_alpha_premultiplication() {
        let width = 320u32;
        let height = 160u32;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for (i, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if i % 2 == 0 {
                // Opaque bright teal pixel
                px.copy_from_slice(&[5, 171, 163, 255]);
            } else {
                // Fully transparent black pixel (would cause dark halo if not premultiplied)
                px.copy_from_slice(&[0, 0, 0, 0]);
            }
        }
        let decoded = DecodedImage {
            width,
            height,
            pixels: PixelBuffer::Rgba8(pixels),
            format: InputFormat::Png,
            has_alpha: true,
            metadata: RawMetadata::default(),
        };

        let (tw, th, resized) =
            decoded_to_rgba_resized(&decoded, THUMBNAIL_MAX_EDGE, FirFilterType::Bilinear)
                .expect("resize should succeed");
        assert_eq!((tw, th), (96, 48));
        assert_eq!(resized.len(), (tw * th * 4) as usize);
        // Center pixel should remain close to bright teal (not darkened toward 0, 85, 81).
        let center_idx = ((24 * tw + 48) * 4) as usize;
        assert!(
            resized[center_idx + 1] > 140,
            "green channel should stay bright: {}",
            resized[center_idx + 1]
        );
        assert!(
            resized[center_idx + 2] > 130,
            "blue channel should stay bright: {}",
            resized[center_idx + 2]
        );
    }
}
