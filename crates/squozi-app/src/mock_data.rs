//! Deterministic lightweight mock data & synthetic imagery for the Brief #01 prototype.
//!
//! Generates 300 virtualized Queue rows sharing 12 lightweight `64x64` thumbnails (<= 96px)
//! and a single synthetic `960x640` multi-tone photographic texture for the Preview stage,
//! without pulling in any imaging crates yet.

use std::sync::Arc;

use gpui::RenderImage;

use crate::images::rgba_to_render_image;

/// Number of mock queue rows required by Brief #01.
pub const MOCK_QUEUE_ITEM_COUNT: usize = 300;
/// Synthetic Preview source width in px.
pub const PREVIEW_IMAGE_WIDTH: u32 = 960;
/// Synthetic Preview source height in px.
pub const PREVIEW_IMAGE_HEIGHT: u32 = 640;

/// Metadata for a single mock queue row.
#[derive(Clone)]
pub struct MockQueueRow {
    pub filename: String,
    pub original_size_label: String,
    pub compressed_size_label: String,
    pub size_summary: String,
    pub delta_label: String,
    pub conversion_badge: String,
    pub is_optimized: bool,
    #[allow(dead_code)]
    pub original_kb: usize,
    pub thumbnail: Option<Arc<RenderImage>>,
}

/// Formats the Queue footer summary string (e.g. `"300 images · 742 MB"`).
#[allow(dead_code)]
#[must_use]
pub fn format_queue_footer_summary(count: usize, total_kb: usize) -> String {
    if count == 0 {
        return "0 images".to_string();
    }
    let noun = if count == 1 { "image" } else { "images" };
    let total_mb = total_kb as f64 / 1024.0;
    if total_mb >= 1024.0 {
        format!("{count} {noun} · {:.2} GB", total_mb / 1024.0)
    } else {
        format!("{count} {noun} · {total_mb:.0} MB")
    }
}

/// Builds 300 mock queue rows sharing a small palette of `64x64` synthetic thumbnails
/// so startup is instant and RAM stays minimal.
#[must_use]
pub fn build_mock_queue_rows() -> Vec<MockQueueRow> {
    let thumb_palette: Vec<Option<Arc<RenderImage>>> = (0..12)
        .map(|variant| rgba_to_render_image(64, 64, generate_thumbnail_rgba(variant)).ok())
        .collect();

    const PREFIXES: [&str; 8] = [
        "IMG_2026",
        "DSC_048",
        "PXL_Studio",
        "Render_Hero",
        "Product_Shot",
        "RAW_Export",
        "Scan_Archive",
        "Landscape",
    ];
    const VARIANTS: [(&str, &str, bool); 6] = [
        ("heic", "HEIC → JPEG", false),
        ("jpg", "", false),
        ("png", "", false),
        ("bmp", "BMP → PNG", false),
        ("webp", "", true),
        ("heif", "HEIC → JPEG", false),
    ];

    let mut rows = Vec::with_capacity(MOCK_QUEUE_ITEM_COUNT);
    for idx in 0..MOCK_QUEUE_ITEM_COUNT {
        let prefix = PREFIXES.get(idx % PREFIXES.len()).copied().unwrap_or("IMG");
        let (ext, badge, is_opt) = VARIANTS
            .get(idx % VARIANTS.len())
            .copied()
            .unwrap_or(("jpg", "", false));
        let filename = format!("{prefix}_{:04}.{ext}", idx + 1);

        let orig_kb = 420 + ((idx * 137) % 4800);
        let original_size_label = format!("{:.2} MB", orig_kb as f32 / 1024.0);
        let (compressed_size_label, size_summary, delta_label) = if is_opt {
            (
                original_size_label.clone(),
                format!("{original_size_label} → {original_size_label}"),
                "Optimized".to_string(),
            )
        } else {
            let pct = 28 + ((idx * 19) % 46);
            let comp_kb = orig_kb * (100 - pct) / 100;
            let comp_label = format!("{:.2} MB", comp_kb as f32 / 1024.0);
            (
                comp_label.clone(),
                format!("{original_size_label} → {comp_label}"),
                format!("-{pct}%"),
            )
        };

        rows.push(MockQueueRow {
            filename,
            original_size_label,
            compressed_size_label,
            size_summary,
            delta_label,
            conversion_badge: badge.to_string(),
            is_optimized: is_opt,
            original_kb: orig_kb,
            thumbnail: thumb_palette
                .get(idx % thumb_palette.len().max(1))
                .cloned()
                .flatten(),
        });
    }
    rows
}

/// Generates a crisp `64x64` synthetic gradient/landscape thumbnail as straight RGBA bytes.
fn generate_thumbnail_rgba(variant: usize) -> Vec<u8> {
    const W: u32 = 64;
    const H: u32 = 64;
    let mut rgba = vec![0_u8; (W * H * 4) as usize];

    let hue_shift = (variant as f32) * 0.52;
    let top = [
        (0.35 + 0.35 * hue_shift.sin()).clamp(0.08, 0.92),
        (0.42 + 0.32 * (hue_shift + 2.1).sin()).clamp(0.08, 0.92),
        (0.55 + 0.32 * (hue_shift + 4.2).sin()).clamp(0.08, 0.92),
    ];
    let bot = [
        (0.20 + 0.35 * (hue_shift + 1.4).cos()).clamp(0.06, 0.85),
        (0.28 + 0.30 * (hue_shift + 3.1).cos()).clamp(0.06, 0.85),
        (0.36 + 0.30 * (hue_shift + 5.0).cos()).clamp(0.06, 0.85),
    ];

    let sun_x = 16.0 + ((variant * 11) % 34) as f32;
    let sun_y = 14.0 + ((variant * 7) % 18) as f32;

    for y in 0..H {
        let ty = y as f32 / (H - 1) as f32;
        for x in 0..W {
            let tx = x as f32 / (W - 1) as f32;
            let mut c = [
                top[0] * (1.0 - ty) + bot[0] * ty,
                top[1] * (1.0 - ty) + bot[1] * ty,
                top[2] * (1.0 - ty) + bot[2] * ty,
            ];

            let dx = x as f32 - sun_x;
            let dy = y as f32 - sun_y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 14.0 {
                let glow = (1.0 - dist / 14.0).powi(2) * 0.65;
                c[0] = (c[0] + glow).min(1.0);
                c[1] = (c[1] + glow * 0.92).min(1.0);
                c[2] = (c[2] + glow * 0.78).min(1.0);
            }

            let ridge = 0.66 + 0.10 * ((tx * std::f32::consts::TAU) + hue_shift).sin();
            if ty > ridge {
                c[0] *= 0.42;
                c[1] *= 0.46;
                c[2] *= 0.54;
            }

            let off = ((y * W + x) * 4) as usize;
            write_pixel(&mut rgba, off, c);
        }
    }
    rgba
}

fn write_pixel(buf: &mut [u8], off: usize, c: [f32; 3]) {
    if let Some(px) = buf.get_mut(off..off + 4) {
        px[0] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
        px[1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
        px[2] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
        px[3] = 255;
    }
}

/// Generates a rich multi-tone `960x640` synthetic scene (sunset sky, luminous sun, layered
/// ridges, water shimmer) for the Preview stage and Layer 3 `backdrop_blur` verification.
#[must_use]
pub fn generate_mock_preview_image() -> Option<Arc<RenderImage>> {
    let (w, h) = (PREVIEW_IMAGE_WIDTH, PREVIEW_IMAGE_HEIGHT);
    let mut rgba = vec![0_u8; (w * h * 4) as usize];

    for y in 0..h {
        let ty = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let tx = x as f32 / (w - 1) as f32;

            let mut r = 0.11 + 0.76 * ty.powf(1.35) + 0.08 * tx;
            let mut g = 0.18 + 0.44 * (ty * std::f32::consts::PI * 0.85).sin();
            let mut b = 0.36 + 0.34 * (1.0 - ty) + 0.12 * (1.0 - tx);

            let dx = (tx - 0.68) * 1.5;
            let dy = ty - 0.30;
            let sun_d = (dx * dx + dy * dy).sqrt();
            if sun_d < 0.32 {
                let halo = (1.0 - sun_d / 0.32).powi(2);
                r += halo * 0.55;
                g += halo * 0.42;
                b += halo * 0.20;
            }
            if sun_d < 0.085 {
                let core = (1.0 - sun_d / 0.085).sqrt();
                r = r * (1.0 - core) + core;
                g = g * (1.0 - core) + 0.96 * core;
                b = b * (1.0 - core) + 0.84 * core;
            }

            let band = ((tx * 24.0).sin() * (ty * 16.0).cos()) * 0.015;
            r += band;
            g += band;
            b += band;

            let ridge1 = 0.56 + 0.07 * (tx * 7.5 + 0.4).sin() + 0.03 * (tx * 19.0).cos();
            if ty > ridge1 {
                let depth = ((ty - ridge1) / 0.25).clamp(0.0, 1.0);
                r = 0.16 * (1.0 - depth) + 0.08 * depth;
                g = 0.21 * (1.0 - depth) + 0.12 * depth;
                b = 0.32 * (1.0 - depth) + 0.20 * depth;
            }

            let ridge2 = 0.69 + 0.06 * (tx * 5.2 + 2.3).sin() + 0.025 * (tx * 14.0).sin();
            if ty > ridge2 {
                let depth = ((ty - ridge2) / 0.31).clamp(0.0, 1.0);
                r = 0.06 + 0.04 * (1.0 - depth);
                g = 0.15 + 0.14 * (1.0 - depth) * (0.4 + 0.6 * tx);
                b = 0.20 + 0.14 * (1.0 - depth);
            }

            if ty > 0.80 {
                let refl = ((tx * 42.0 + (ty * 60.0).sin() * 2.0).sin() * 0.5 + 0.5) * 0.16;
                let center_glow = (1.0 - ((tx - 0.68).abs() * 2.4).min(1.0)).powi(2);
                r += refl * center_glow * 1.4;
                g += refl * center_glow * 1.1;
                b += refl * 0.6;
            }

            let off = ((y * w + x) * 4) as usize;
            write_pixel(&mut rgba, off, [r, g, b]);
        }
    }
    rgba_to_render_image(w, h, rgba).ok()
}
