//! Pixel-buffer helpers bridging plain RGBA data and `gpui-ce` [`RenderImage`]s.
//!
//! `gpui-ce = "=0.3.0"` stores [`RenderImage`] frames as **BGRA** bytes, so every RGBA
//! buffer produced here has its red/blue channels swapped before wrapping.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::RenderImage;
use image::imageops::FilterType;
use image::{Frame, RgbaImage};
use squozi_core::SquoziError;

/// Logical Titlebar logo edge length in px.
pub const TITLEBAR_LOGO_LOGICAL_PX: f32 = 24.0;
/// Lanczos3-downscaled source edge length (`2x` for crisp 100%-200% DPI rendering).
const TITLEBAR_LOGO_SOURCE_PX: u32 = 48;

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
