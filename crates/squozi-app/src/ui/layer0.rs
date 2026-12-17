//! Layer 0: the internal Squozi canvas (base `CanvasTone` + ambient accent lighting).
//!
//! `gpui-ce` has no radial gradient, so the smooth bottom-right elliptical Accent Glow and the
//! subtle top-left counter-diffusion are evaluated analytically into a tiny `160x100` image
//! (64 KB, well under a millisecond) that the GPU bilinearly stretches over the whole window.
//! No orbs or geometric shapes are drawn, and nothing here touches DWM Acrylic/Mica.

use std::sync::Arc;

use gpui::{Bounds, Pixels, RenderImage, Size, point, px, size};
use squozi_core::{AccentColor, CanvasTone, ResolvedTheme, SquoziError};

use crate::images::rgba_to_render_image;

pub const LAYER0_WIDTH: u32 = 160;
pub const LAYER0_HEIGHT: u32 = 100;
/// 2-texel edge-clamped border on all 4 sides so DirectX 11 bilinear sampling never blends
/// against unallocated transparent-black `(0, 0, 0, 0)` atlas texels.
pub const LAYER0_PAD: u32 = 2;
pub const LAYER0_TEXTURE_WIDTH: u32 = LAYER0_WIDTH + LAYER0_PAD * 2;
pub const LAYER0_TEXTURE_HEIGHT: u32 = LAYER0_HEIGHT + LAYER0_PAD * 2;

/// Returns `image_bounds` expanded by the `LAYER0_PAD` texel ratio so `window.paint_image`
/// crops strictly to the inner `160x100` region while keeping 2 opaque replicated border texels
/// available to the GPU bilinear sampler on all 4 edges.
#[must_use]
pub fn layer0_image_bounds(viewport: Size<Pixels>) -> Bounds<Pixels> {
    let vp_w = f32::from(viewport.width);
    let vp_h = f32::from(viewport.height);
    let pad_x = vp_w * (LAYER0_PAD as f32 / LAYER0_WIDTH as f32);
    let pad_y = vp_h * (LAYER0_PAD as f32 / LAYER0_HEIGHT as f32);
    Bounds::new(
        point(px(-pad_x), px(-pad_y)),
        size(px(vp_w + pad_x * 2.0), px(vp_h + pad_y * 2.0)),
    )
}

/// Cache key: Layer 0 only depends on these five inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer0Key {
    pub theme: ResolvedTheme,
    pub accent: AccentColor,
    pub canvas_tone: CanvasTone,
    pub glow_x1000: u16,
    pub ambient_tint_enabled: bool,
}

impl Layer0Key {
    #[must_use]
    pub fn new(
        theme: ResolvedTheme,
        accent: AccentColor,
        canvas_tone: CanvasTone,
        glow_intensity: f32,
        ambient_tint_enabled: bool,
    ) -> Self {
        Self {
            theme,
            accent,
            canvas_tone,
            glow_x1000: (glow_intensity.clamp(0.0, 1.0) * 1000.0).round() as u16,
            ambient_tint_enabled,
        }
    }

    fn glow(self) -> f32 {
        f32::from(self.glow_x1000) / 1000.0
    }
}

/// Smooth 4-stop falloff (`0% -> 35% -> 70% -> 100%`) with smoothstep easing.
fn ambient_glow_falloff(distance: f32) -> f32 {
    const STOPS: [(f32, f32); 4] = [(0.0, 1.0), (0.35, 0.62), (0.70, 0.20), (1.0, 0.0)];
    if distance >= 1.0 {
        return 0.0;
    }
    for pair in STOPS.windows(2) {
        if let [(d0, v0), (d1, v1)] = *pair
            && distance <= d1
        {
            let t = ((distance - d0) / (d1 - d0)).clamp(0.0, 1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            return v0 + (v1 - v0) * eased;
        }
    }
    0.0
}

/// Renders straight RGBA bytes for Layer 0 (`164x104` with 2-texel `CLAMP_TO_EDGE` border).
#[must_use]
pub fn render_layer0_rgba(key: Layer0Key) -> Vec<u8> {
    let (w, h) = (LAYER0_WIDTH as usize, LAYER0_HEIGHT as usize);
    let pad = LAYER0_PAD as usize;
    let (tex_w, tex_h) = (
        LAYER0_TEXTURE_WIDTH as usize,
        LAYER0_TEXTURE_HEIGHT as usize,
    );
    let base_rgba = key.canvas_tone.base_canvas_bg(key.theme);
    if !key.ambient_tint_enabled {
        let mut rgba = vec![0_u8; tex_w * tex_h * 4];
        for pixel in rgba.as_chunks_mut::<4>().0 {
            *pixel = [base_rgba.r, base_rgba.g, base_rgba.b, 255];
        }
        return rgba;
    }

    let accent = key.accent.palette(key.theme).core.to_rgb_f32();
    let base = base_rgba.to_rgb_f32();
    let wash = key.canvas_tone.accent_wash_alpha(key.theme);
    let bg = [
        base[0] * (1.0 - wash) + accent[0] * wash,
        base[1] * (1.0 - wash) + accent[1] * wash,
        base[2] * (1.0 - wash) + accent[2] * wash,
    ];

    let glow = key.glow();
    let peak = if key.theme.is_dark() {
        (glow * 1.12).min(0.65)
    } else {
        glow
    };
    let (counter_rgb, counter_alpha) = match (key.theme, key.canvas_tone) {
        (ResolvedTheme::Dark, CanvasTone::Subtle) => ([0.24, 0.30, 0.44], (glow * 0.42).min(0.24)),
        (ResolvedTheme::Dark, CanvasTone::DeepTinted) => {
            ([0.15, 0.20, 0.32], (glow * 0.32).min(0.18))
        }
        (ResolvedTheme::Light, CanvasTone::Subtle) => ([0.86, 0.90, 0.96], (glow * 0.55).min(0.30)),
        (ResolvedTheme::Light, CanvasTone::DeepTinted) => {
            ([0.78, 0.83, 0.91], (glow * 0.45).min(0.24))
        }
    };

    let (wf, hf) = (w as f32, h as f32);
    // Primary bottom-right Accent Glow (0.88W, 0.96H) radii (0.78W, 0.75H).
    let (cx, cy, rx, ry) = (0.88 * wf, 0.96 * hf, 0.78 * wf, 0.75 * hf);
    // Subtle top-left counter-glow (0.14W, 0.12H) radii (0.58W, 0.54H).
    let (c2x, c2y, r2x, r2y) = (0.14 * wf, 0.12 * hf, 0.58 * wf, 0.54 * hf);

    let mut rgba = vec![255_u8; tex_w * tex_h * 4];
    for ty in 0..tex_h {
        let y = ty.saturating_sub(pad).min(h - 1);
        let yf = y as f32 + 0.5;
        for tx in 0..tex_w {
            let x = tx.saturating_sub(pad).min(w - 1);
            let xf = x as f32 + 0.5;

            let d2 = (((xf - c2x) / r2x).powi(2) + ((yf - c2y) / r2y).powi(2)).sqrt();
            let a2 = counter_alpha * ambient_glow_falloff(d2);
            let mut px = [
                bg[0] * (1.0 - a2) + counter_rgb[0] * a2,
                bg[1] * (1.0 - a2) + counter_rgb[1] * a2,
                bg[2] * (1.0 - a2) + counter_rgb[2] * a2,
            ];

            let d1 = (((xf - cx) / rx).powi(2) + ((yf - cy) / ry).powi(2)).sqrt();
            let a1 = peak * ambient_glow_falloff(d1);
            for (channel, glow_channel) in px.iter_mut().zip(accent) {
                *channel = *channel * (1.0 - a1) + glow_channel * a1;
            }

            if let Some(out) = rgba.get_mut((ty * tex_w + tx) * 4..(ty * tex_w + tx) * 4 + 3) {
                for (dst, src) in out.iter_mut().zip(px) {
                    *dst = (src.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
    }
    rgba
}

/// Builds the GPU image for Layer 0 (`164x104` padded).
pub fn build_layer0_image(key: Layer0Key) -> Result<Arc<RenderImage>, SquoziError> {
    rgba_to_render_image(
        LAYER0_TEXTURE_WIDTH,
        LAYER0_TEXTURE_HEIGHT,
        render_layer0_rgba(key),
    )
}

/// Renders straight RGBA bytes (`164x104` padded) for `SettingsWindow`'s Layer 2 glass sidebar:
/// clean theme-matched base with a very subtle accent ambient tint anchored at the bottom-left
/// corner `(0.12W, 0.94H)` when `ambient_tint_enabled == true`.
#[must_use]
pub fn render_sidebar_ambient_rgba(key: Layer0Key) -> Vec<u8> {
    let (w, h) = (LAYER0_WIDTH as usize, LAYER0_HEIGHT as usize);
    let pad = LAYER0_PAD as usize;
    let (tex_w, tex_h) = (
        LAYER0_TEXTURE_WIDTH as usize,
        LAYER0_TEXTURE_HEIGHT as usize,
    );
    let base_rgba = key.canvas_tone.base_canvas_bg(key.theme);
    if !key.ambient_tint_enabled {
        let mut rgba = vec![0_u8; tex_w * tex_h * 4];
        for pixel in rgba.as_chunks_mut::<4>().0 {
            *pixel = [base_rgba.r, base_rgba.g, base_rgba.b, 255];
        }
        return rgba;
    }

    let accent = key.accent.palette(key.theme).core.to_rgb_f32();
    let base = base_rgba.to_rgb_f32();
    // Keep the Settings sidebar tint gentler than the main workspace so navigation text stays crisp.
    let peak = if key.theme.is_dark() { 0.24 } else { 0.18 };
    let (wf, hf) = (w as f32, h as f32);
    // Bottom-left anchored elliptical ambient glow.
    let (cx, cy, rx, ry) = (0.12 * wf, 0.94 * hf, 0.92 * wf, 0.64 * hf);

    let mut rgba = vec![255_u8; tex_w * tex_h * 4];
    for ty in 0..tex_h {
        let y = ty.saturating_sub(pad).min(h - 1);
        let yf = y as f32 + 0.5;
        for tx in 0..tex_w {
            let x = tx.saturating_sub(pad).min(w - 1);
            let xf = x as f32 + 0.5;
            let d = (((xf - cx) / rx).powi(2) + ((yf - cy) / ry).powi(2)).sqrt();
            let alpha = peak * ambient_glow_falloff(d);
            let mut rgb = [0.0_f32; 3];
            for i in 0..3 {
                rgb[i] = base[i] * (1.0 - alpha) + accent[i] * alpha;
            }
            if let Some(out) = rgba.get_mut((ty * tex_w + tx) * 4..(ty * tex_w + tx) * 4 + 3) {
                for (dst, src) in out.iter_mut().zip(rgb) {
                    *dst = (src.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
    }
    rgba
}

/// Builds the GPU image for `SettingsWindow`'s Layer 2 glass sidebar (`164x104` padded).
pub fn build_sidebar_ambient_image(key: Layer0Key) -> Result<Arc<RenderImage>, SquoziError> {
    rgba_to_render_image(
        LAYER0_TEXTURE_WIDTH,
        LAYER0_TEXTURE_HEIGHT,
        render_sidebar_ambient_rgba(key),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tex_px(rgba: &[u8], tx: usize, ty: usize) -> [u8; 4] {
        let i = (ty * LAYER0_TEXTURE_WIDTH as usize + tx) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn px(rgba: &[u8], x: usize, y: usize) -> [u8; 3] {
        let p = tex_px(rgba, x + LAYER0_PAD as usize, y + LAYER0_PAD as usize);
        [p[0], p[1], p[2]]
    }

    #[test]
    fn layer0_has_padded_size_clamped_borders_and_bottom_right_accent_glow() {
        let key = Layer0Key::new(
            ResolvedTheme::Light,
            AccentColor::Teal,
            CanvasTone::Subtle,
            0.35,
            true,
        );
        let rgba = render_layer0_rgba(key);
        assert_eq!(
            rgba.len(),
            (LAYER0_TEXTURE_WIDTH * LAYER0_TEXTURE_HEIGHT * 4) as usize
        );

        let glow = px(&rgba, 140, 95);
        let far = px(&rgba, 80, 2);
        // Teal glow pulls red down at the bottom-right versus the near-neutral canvas.
        assert!(glow[0] < far[0], "glow={glow:?} far={far:?}");

        // Border pad texels must be 100% opaque and replicate the adjacent interior edge.
        let pad = LAYER0_PAD as usize;
        let max_x = LAYER0_TEXTURE_WIDTH as usize - 1;
        let max_y = LAYER0_TEXTURE_HEIGHT as usize - 1;
        assert_eq!(tex_px(&rgba, 0, 0), tex_px(&rgba, pad, pad));
        assert_eq!(tex_px(&rgba, max_x, 0), tex_px(&rgba, max_x - pad, pad));
        assert_eq!(tex_px(&rgba, 0, max_y), tex_px(&rgba, pad, max_y - pad));
        assert_eq!(
            tex_px(&rgba, max_x, max_y),
            tex_px(&rgba, max_x - pad, max_y - pad)
        );
        assert_eq!(tex_px(&rgba, 0, 0)[3], 255);
        assert_eq!(tex_px(&rgba, max_x, max_y)[3], 255);
    }

    #[test]
    fn layer0_ambient_tint_off_renders_pure_base_canvas() {
        for tone in [CanvasTone::Subtle, CanvasTone::DeepTinted] {
            for theme in [ResolvedTheme::Light, ResolvedTheme::Dark] {
                let key = Layer0Key::new(theme, AccentColor::Coral, tone, 0.35, false);
                let rgba = render_layer0_rgba(key);
                let expected = tone.base_canvas_bg(theme);
                assert_eq!(px(&rgba, 0, 0), [expected.r, expected.g, expected.b]);
                assert_eq!(px(&rgba, 140, 95), [expected.r, expected.g, expected.b]);
                assert_eq!(px(&rgba, 80, 50), [expected.r, expected.g, expected.b]);
            }
        }
    }

    #[test]
    fn glow_and_ambient_toggle_change_key_and_falloff_is_monotonic() {
        let a = Layer0Key::new(
            ResolvedTheme::Dark,
            AccentColor::Coral,
            CanvasTone::DeepTinted,
            0.35,
            true,
        );
        let b = Layer0Key::new(
            ResolvedTheme::Dark,
            AccentColor::Coral,
            CanvasTone::DeepTinted,
            0.35,
            false,
        );
        assert_ne!(a, b);
        let mut last = f32::MAX;
        for step in 0..=20 {
            let v = ambient_glow_falloff(step as f32 / 20.0);
            assert!(v <= last + 1e-6);
            last = v;
        }
        assert_eq!(ambient_glow_falloff(1.2), 0.0);
    }
}
