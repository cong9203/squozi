//! 3-format output encoder pipeline (MozJPEG, PNG + `quantizr` + `oxipng`, WebP) with
//! alpha flattening, cooperative cancellation, and metadata/ICC injection.

use std::sync::atomic::{AtomicBool, Ordering};

use enough::{Stop, StopReason};
use mozjpeg_rs::{Encoder as MozJpegEncoder, Preset as MozJpegPreset, Subsampling};

use crate::error::CoreError;
use crate::imaging::metadata::{inject_metadata, process_metadata};
use crate::imaging::{CompressionOutput, DecodedImage, PixelBuffer, check_cancelled};
use crate::presets::{
    AlphaBackground, ChromaSubsampling, CompressionSettings, ExecutionMode, ResolvedJpegParams,
    ResolvedPngParams, ResolvedWebpParams, TargetFormat,
};

/// Bridges `Option<&AtomicBool>` to `mozjpeg_rs::Stop` (`enough::Stop`) for cooperative
/// cancellation inside MozJPEG scans.
struct AtomicStop<'a>(Option<&'a AtomicBool>);

impl Stop for AtomicStop<'_> {
    #[inline]
    fn check(&self) -> Result<(), StopReason> {
        if self.0.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            Err(StopReason::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Composites an 8-bit `Rgba8` buffer over an opaque `RGB` background color for JPEG export.
#[must_use]
pub fn flatten_rgba_to_rgb(rgba: &[u8], background: AlphaBackground) -> Vec<u8> {
    let [bg_r, bg_g, bg_b] = background.to_rgb();
    let mut rgb = Vec::with_capacity((rgba.len() / 4) * 3);
    for px in rgba.as_chunks::<4>().0 {
        let a = u16::from(px[3]);
        if a == 255 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        } else if a == 0 {
            rgb.push(bg_r);
            rgb.push(bg_g);
            rgb.push(bg_b);
        } else {
            let inv_a = 255 - a;
            let r = ((u16::from(px[0]) * a + u16::from(bg_r) * inv_a + 127) / 255) as u8;
            let g = ((u16::from(px[1]) * a + u16::from(bg_g) * inv_a + 127) / 255) as u8;
            let b = ((u16::from(px[2]) * a + u16::from(bg_b) * inv_a + 127) / 255) as u8;
            rgb.push(r);
            rgb.push(g);
            rgb.push(b);
        }
    }
    rgb
}

/// Encodes a [`DecodedImage`] to the resolved target format, applies optional optimization,
/// processes metadata per [`crate::presets::MetadataMode`], and injects ICC + retained metadata.
pub fn encode_image(
    decoded: &DecodedImage,
    settings: &CompressionSettings,
    mode: ExecutionMode,
    cancel: Option<&AtomicBool>,
) -> Result<CompressionOutput, CoreError> {
    check_cancelled(cancel)?;
    let target = settings.resolve_target_format(decoded.format);

    let encoded_bytes = match target {
        TargetFormat::Jpeg => {
            let params = settings.resolve_jpeg();
            encode_jpeg(decoded, params, cancel)?
        }
        TargetFormat::Png => {
            let params = settings.resolve_png(mode);
            encode_png(decoded, params, cancel)?
        }
        TargetFormat::Webp => {
            let params = settings.resolve_webp();
            encode_webp(decoded, params, cancel)?
        }
    };

    check_cancelled(cancel)?;
    let processed_meta = process_metadata(&decoded.metadata, settings.metadata_mode)?;
    check_cancelled(cancel)?;
    let final_bytes = inject_metadata(target, encoded_bytes, &processed_meta)?;

    let format_changed = decoded.format.as_target_format() != Some(target);
    Ok(CompressionOutput {
        bytes: final_bytes,
        input_format: decoded.format,
        output_format: target,
        width: decoded.width,
        height: decoded.height,
        format_changed,
    })
}

fn encode_jpeg(
    decoded: &DecodedImage,
    params: ResolvedJpegParams,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<u8>, CoreError> {
    check_cancelled(cancel)?;
    let owned_rgb: Vec<u8>;
    let rgb_slice: &[u8] = match &decoded.pixels {
        PixelBuffer::Rgb8(rgb) => rgb.as_slice(),
        PixelBuffer::Rgba8(rgba) => {
            owned_rgb = flatten_rgba_to_rgb(rgba, params.alpha_background);
            owned_rgb.as_slice()
        }
    };

    let preset = if params.progressive {
        MozJpegPreset::ProgressiveBalanced
    } else {
        MozJpegPreset::BaselineBalanced
    };
    let subsampling = match params.subsampling {
        ChromaSubsampling::Yuv420 => Subsampling::S420,
        ChromaSubsampling::Yuv444 => Subsampling::S444,
    };

    let stop = AtomicStop(cancel);
    MozJpegEncoder::new(preset)
        .quality(params.quality)
        .progressive(params.progressive)
        .subsampling(subsampling)
        .encode_rgb_with_stop(rgb_slice, decoded.width, decoded.height, &stop)
        .map_err(|err| {
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
                || matches!(err, mozjpeg_rs::Error::Cancelled)
            {
                CoreError::Cancelled
            } else {
                CoreError::Encode(format!("MozJPEG encode failed: {err}"))
            }
        })
}

fn encode_png(
    decoded: &DecodedImage,
    params: ResolvedPngParams,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<u8>, CoreError> {
    check_cancelled(cancel)?;
    let raw_png = if params.lossy {
        encode_lossy_indexed_png(decoded, params.quality, params.dithering_level)?
    } else {
        encode_lossless_png(decoded)?
    };

    check_cancelled(cancel)?;
    if let Some(level) = params.oxipng_level {
        let mut opts = oxipng::Options::from_preset(level);
        // Never strip `iCCP` or other chunks during optimization.
        opts.strip = oxipng::StripChunks::None;
        oxipng::optimize_from_memory(&raw_png, &opts)
            .map_err(|e| CoreError::Encode(format!("oxipng optimization failed: {e}")))
    } else {
        Ok(raw_png)
    }
}

fn encode_lossless_png(decoded: &DecodedImage) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, decoded.width, decoded.height);
    encoder.set_depth(png::BitDepth::Eight);
    let data = match &decoded.pixels {
        PixelBuffer::Rgb8(rgb) => {
            encoder.set_color(png::ColorType::Rgb);
            rgb.as_slice()
        }
        PixelBuffer::Rgba8(rgba) => {
            encoder.set_color(png::ColorType::Rgba);
            rgba.as_slice()
        }
    };
    let mut writer = encoder
        .write_header()
        .map_err(|e| CoreError::Encode(format!("PNG header write failed: {e}")))?;
    writer
        .write_image_data(data)
        .map_err(|e| CoreError::Encode(format!("PNG data write failed: {e}")))?;
    drop(writer);
    Ok(out)
}

/// Quantizes pixels via `quantizr` and writes a true `ColorType::Indexed` (`PLTE` + optional
/// `tRNS`) PNG directly via the `png` crate.
fn encode_lossy_indexed_png(
    decoded: &DecodedImage,
    quality: u8,
    dithering_level: f32,
) -> Result<Vec<u8>, CoreError> {
    let owned_rgba: Vec<u8>;
    let rgba_slice: &[u8] = match &decoded.pixels {
        PixelBuffer::Rgba8(rgba) => rgba.as_slice(),
        PixelBuffer::Rgb8(rgb) => {
            let mut buf = Vec::with_capacity((rgb.len() / 3) * 4);
            for px in rgb.as_chunks::<3>().0 {
                buf.extend_from_slice(px);
                buf.push(255);
            }
            owned_rgba = buf;
            owned_rgba.as_slice()
        }
    };

    let width = decoded.width as usize;
    let height = decoded.height as usize;
    let q_img = quantizr::Image::new(rgba_slice, width, height)
        .map_err(|e| CoreError::Encode(format!("quantizr image init failed: {e}")))?;

    // Map `quality` (1..=100) into `quantizr` palette size `2..=256`.
    let max_colors =
        (((f32::from(quality.clamp(1, 100)) / 100.0) * 254.0).round() as i32 + 2).clamp(2, 256);
    let mut q_opts = quantizr::Options::default();
    q_opts
        .set_max_colors(max_colors)
        .map_err(|e| CoreError::Encode(format!("quantizr options failed: {e}")))?;

    let mut q_res = quantizr::QuantizeResult::quantize(&q_img, &q_opts);
    q_res
        .set_dithering_level(dithering_level.clamp(0.0, 1.0))
        .map_err(|e| CoreError::Encode(format!("quantizr dithering failed: {e}")))?;

    let pixel_count = width
        .checked_mul(height)
        .ok_or_else(|| CoreError::Encode("PNG pixel count overflow".into()))?;
    let mut indices = vec![0u8; pixel_count];
    q_res
        .remap_image(&q_img, &mut indices)
        .map_err(|e| CoreError::Encode(format!("quantizr remap failed: {e}")))?;

    let palette = q_res.get_palette();
    let count = (palette.count as usize).min(palette.entries.len());
    if count == 0 {
        return Err(CoreError::Encode(
            "quantizr produced an empty palette".into(),
        ));
    }

    let mut plte = Vec::with_capacity(count * 3);
    let mut trns = Vec::with_capacity(count);
    for entry in &palette.entries[..count] {
        plte.push(entry.r);
        plte.push(entry.g);
        plte.push(entry.b);
        trns.push(entry.a);
    }
    while trns.last() == Some(&255) {
        trns.pop();
    }

    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, decoded.width, decoded.height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_palette(plte);
    if !trns.is_empty() {
        encoder.set_trns(trns);
    }
    let mut writer = encoder
        .write_header()
        .map_err(|e| CoreError::Encode(format!("indexed PNG header write failed: {e}")))?;
    writer
        .write_image_data(&indices)
        .map_err(|e| CoreError::Encode(format!("indexed PNG data write failed: {e}")))?;
    drop(writer);
    Ok(out)
}

fn encode_webp(
    decoded: &DecodedImage,
    params: ResolvedWebpParams,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<u8>, CoreError> {
    check_cancelled(cancel)?;
    let mut config = webp::WebPConfig::new()
        .map_err(|_| CoreError::Encode("failed to initialize WebPConfig".into()))?;
    config.lossless = i32::from(params.lossless);
    config.quality = f32::from(params.quality);
    config.method = params.effort;
    config.alpha_quality = params.alpha_quality;
    config.exact = i32::from(params.exact);
    config.use_sharp_yuv = i32::from(params.smart_subsample);
    config.alpha_compression = if params.lossless { 0 } else { 1 };

    let encoder = match &decoded.pixels {
        PixelBuffer::Rgb8(rgb) => webp::Encoder::from_rgb(rgb, decoded.width, decoded.height),
        PixelBuffer::Rgba8(rgba) => webp::Encoder::from_rgba(rgba, decoded.width, decoded.height),
    };

    let mem = encoder
        .encode_advanced(&config)
        .map_err(|err| CoreError::Encode(format!("WebP encode failed: {err:?}")))?;
    Ok(mem.to_vec())
}
