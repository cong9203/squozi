//! Design tokens (`docs/DESIGN_SYSTEM.md`) resolved into `gpui-ce` colors.
//!
//! All palette data comes from `squozi-core`; this module only converts it into
//! [`gpui::Rgba`] values and derives the glass material tokens from [`GlassParams`].

use std::sync::Arc;

use gpui::{FontFeatures, Rgba, linear_color_stop, linear_gradient, rgb_to_hsla};
use squozi_core::{AccentColor, CanvasTone, GlassParams, ResolvedTheme, RgbaColor, SurfacePalette};

/// Primary UI font family (`Geist` static 400/500/600/700) for all UI labels, titles,
/// filenames, buttons, descriptions, and text badges.
pub const FONT_UI: &str = "Geist";
/// Numeric/metric font family (`Inter` static 400/500/600/700 with `tnum`) for file sizes,
/// deltas, savings percentages, counts, zoom readouts, and system metrics.
pub const FONT_NUM: &str = "Inter";

/// Locked Desktop Utility typography scale in integer logical px for crisp 100% DPI
/// (Brief #01-GPUI.10: `11 / 12 / 13 / 16 / 20px`).
/// - `TEXT_MICRO` (`11px`): format/status/savings badges, uppercase overlines, queue file sizes.
/// - `TEXT_CONTROL` (`12px`): toolbar buttons, segmented controls, preview pills, helper/footer/status text.
/// - `TEXT_BODY` (`13px`): queue filenames, form labels, Card 2 group headers, top bar title/filename, primary CTA.
/// - `TEXT_SECTION` (`16px`, SemiBold 600): settings headings, modal titles, empty-state titles.
/// - `TEXT_DISPLAY` (`20px`, SemiBold 600): About dialog hero title.
pub const TEXT_MICRO: f32 = 11.0;
pub const TEXT_CONTROL: f32 = 12.0;
pub const TEXT_BODY: f32 = 13.0;
pub const TEXT_SECTION: f32 = 16.0;
#[allow(dead_code)]
pub const TEXT_DISPLAY: f32 = 20.0;

/// Matching integer line heights in logical px.
pub const LINE_HEIGHT_MICRO: f32 = 14.0;
#[allow(dead_code)]
pub const LINE_HEIGHT_CONTROL: f32 = 16.0;
pub const LINE_HEIGHT_BODY: f32 = 18.0;
#[allow(dead_code)]
pub const LINE_HEIGHT_SECTION: f32 = 22.0;
#[allow(dead_code)]
pub const LINE_HEIGHT_DISPLAY: f32 = 26.0;

/// OpenType tabular numerals (`tnum=1`) so numeric readouts align cleanly in `Inter`.
#[must_use]
pub fn tabular_nums() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

/// Radii tokens in logical px.
pub const RADIUS_CARD: f32 = 12.0;
pub const RADIUS_ITEM: f32 = 10.0;
pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_BADGE: f32 = 6.0;
/// macOS-style continuous squircle smoothing for the main glass cards.
pub const CARD_SMOOTHING: f32 = 0.6;
/// Preview Floating Pills never blur beyond this radius (Intel Iris Xe budget).
pub const PILL_BLUR_MAX: f32 = 24.0;

/// Builds a [`Rgba`] from 8-bit channels and a float alpha.
#[must_use]
pub fn color(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba::new(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        a.clamp(0.0, 1.0),
    )
}

/// Converts a `squozi-core` token into a `gpui-ce` color.
#[must_use]
pub fn from_core(c: RgbaColor) -> Rgba {
    color(c.r, c.g, c.b, f32::from(c.a) / 255.0)
}

/// Returns `c` with its alpha replaced by `alpha`.
#[must_use]
pub fn with_alpha(c: Rgba, alpha: f32) -> Rgba {
    Rgba::new(c.red, c.green, c.blue, alpha.clamp(0.0, 1.0))
}

/// Fully transparent color used for invisible-but-reserved borders (zero layout shift).
#[must_use]
pub fn transparent() -> Rgba {
    Rgba::new(0.0, 0.0, 0.0, 0.0)
}

/// Blends `c` toward white (`factor > 0`) or black (`factor < 0`) while keeping alpha.
#[must_use]
fn shift_luminance(c: Rgba, factor: f32) -> Rgba {
    if factor >= 0.0 {
        let f = factor.clamp(0.0, 1.0);
        Rgba::new(
            c.red + (1.0 - c.red) * f,
            c.green + (1.0 - c.green) * f,
            c.blue + (1.0 - c.blue) * f,
            c.alpha,
        )
    } else {
        let f = 1.0 + factor.clamp(-1.0, 0.0);
        Rgba::new(c.red * f, c.green * f, c.blue * f, c.alpha)
    }
}

/// Fully resolved token set for one `(theme, accent, canvas tone, glass)` combination.
#[derive(Debug, Clone)]
pub struct Theme {
    /// `true` only when `BackdropStatus::is_glass_active()`.
    pub effective_glass: bool,
    pub glass: GlassParams,

    pub canvas_bg: Rgba,
    pub glass_tint_top: Rgba,
    pub glass_tint_bottom: Rgba,
    pub glass_fallback_bg: Rgba,
    pub surface_opaque: Rgba,
    pub surface_control: Rgba,
    pub surface_subtle: Rgba,
    pub surface_hover: Rgba,
    pub surface_pressed: Rgba,
    pub queue_row_hover: Rgba,
    pub preview_stage_bg: Rgba,
    pub checkerboard_a: Rgba,
    pub checkerboard_b: Rgba,

    pub glass_rim: Rgba,
    pub specular_top: Rgba,
    pub shadow_lift: Rgba,
    pub shadow_contact: Rgba,

    pub pill_bg: Rgba,
    pub pill_border: Rgba,
    pub pill_shadow: Rgba,

    pub glass_btn_bg: Rgba,
    pub glass_btn_hover: Rgba,
    pub glass_btn_pressed: Rgba,
    pub glass_btn_border: Rgba,
    pub glass_btn_shadow: Rgba,

    pub seg_track_bg: Rgba,
    pub seg_pill_top: Rgba,
    pub seg_pill_bottom: Rgba,
    pub seg_pill_border: Rgba,
    pub seg_pill_specular: Rgba,
    pub seg_pill_shadow: Rgba,
    pub toggle_off_track: Rgba,

    pub cta_glass_top: Rgba,
    pub cta_glass_bottom: Rgba,
    pub cta_hover_top: Rgba,
    pub cta_hover_bottom: Rgba,
    pub cta_pressed: Rgba,
    pub cta_border: Rgba,
    pub cta_specular: Rgba,
    pub cta_shadow: Rgba,

    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub border_hairline: Rgba,
    pub border_control: Rgba,

    pub accent_core: Rgba,
    pub cta_fill: Rgba,
    pub on_accent: Rgba,
    pub accent_soft_tint: Rgba,
    pub accent_border_tint: Rgba,

    pub status_saved: Rgba,
    pub status_saved_pill: Rgba,
    pub status_optimized: Rgba,
    pub status_optimized_pill: Rgba,
    pub status_warning: Rgba,
    pub status_error: Rgba,
    pub status_error_pill: Rgba,
}

impl Theme {
    #[must_use]
    pub fn new(
        resolved: ResolvedTheme,
        accent: AccentColor,
        canvas_tone: CanvasTone,
        effective_glass: bool,
        glass: GlassParams,
    ) -> Self {
        let glass = glass.clamped();
        let dark = resolved.is_dark();
        let surface = SurfacePalette::for_theme(resolved);
        let ap = accent.palette(resolved);
        let opacity_scale = glass.glass_opacity / 0.72;
        let rim_scale = glass.specular_rim / 0.92;
        let lift = glass.shadow_lift;

        let (tint_top, tint_bottom) = if dark {
            (
                color(0x24, 0x29, 0x34, (0.66 * opacity_scale).clamp(0.08, 0.94)),
                color(0x16, 0x19, 0x21, (0.56 * opacity_scale).clamp(0.05, 0.90)),
            )
        } else {
            (
                color(255, 255, 255, (0.80 * opacity_scale).clamp(0.08, 0.96)),
                color(255, 255, 255, (0.62 * opacity_scale).clamp(0.05, 0.90)),
            )
        };
        let (rim, specular, sh_lift, sh_contact) = if dark {
            (
                color(255, 255, 255, (0.16 * rim_scale).clamp(0.015, 0.40)),
                color(255, 255, 255, (0.20 * rim_scale).clamp(0.015, 0.45)),
                color(0, 0, 0, (0.46 * lift).clamp(0.0, 0.85)),
                color(0, 0, 0, (0.36 * lift).clamp(0.0, 0.75)),
            )
        } else {
            (
                color(255, 255, 255, (0.92 * rim_scale).clamp(0.08, 1.0)),
                color(255, 255, 255, (0.95 * rim_scale).clamp(0.05, 1.0)),
                color(15, 23, 42, (0.08 * lift).clamp(0.0, 0.35)),
                color(15, 23, 42, (0.08 * lift).clamp(0.0, 0.35)),
            )
        };

        let border_hairline = from_core(surface.border_hairline);
        let (pill_glass, pill_fallback, pill_glass_border, pill_shadow) = if dark {
            (
                color(0x14, 0x16, 0x1C, 0.38),
                color(0x1C, 0x20, 0x28, 0.96),
                color(255, 255, 255, 0.16),
                // Outset shadows also tint the pill interior (no interior knock-out in
                // `gpui-ce`), so pills use a reduced shadow alpha.
                color(0, 0, 0, 0.32),
            )
        } else {
            (
                color(255, 255, 255, 0.34),
                color(255, 255, 255, 0.96),
                color(255, 255, 255, 0.75),
                color(15, 23, 42, 0.10),
            )
        };

        let (saved, saved_pill, optimized, optimized_pill, warning, error, error_pill) = if dark {
            (
                color(0x34, 0xD3, 0x99, 1.0),
                color(0x34, 0xD3, 0x99, 0.14),
                color(0x38, 0xBD, 0xF8, 1.0),
                color(0x38, 0xBD, 0xF8, 0.14),
                color(0xFB, 0xBF, 0x24, 1.0),
                color(0xF8, 0x71, 0x71, 1.0),
                color(0xF8, 0x71, 0x71, 0.14),
            )
        } else {
            (
                color(0x04, 0x78, 0x57, 1.0),
                color(0x04, 0x78, 0x57, 0.10),
                color(0x03, 0x69, 0xA1, 1.0),
                color(0x03, 0x69, 0xA1, 0.10),
                color(0xB4, 0x53, 0x09, 1.0),
                color(0xDC, 0x26, 0x26, 1.0),
                color(0xDC, 0x26, 0x26, 0.10),
            )
        };
        let (checkerboard_a, checkerboard_b) = if dark {
            (color(0x23, 0x27, 0x30, 1.0), color(0x1B, 0x1F, 0x27, 1.0))
        } else {
            (color(0xE5, 0xE7, 0xEB, 1.0), color(0xF3, 0xF4, 0xF6, 1.0))
        };

        let (gbtn_bg, gbtn_hover, gbtn_pressed, gbtn_border, gbtn_shadow) = if effective_glass {
            if dark {
                (
                    color(255, 255, 255, 0.085),
                    color(255, 255, 255, 0.145),
                    color(255, 255, 255, 0.195),
                    color(255, 255, 255, 0.16),
                    color(0, 0, 0, 0.28),
                )
            } else {
                (
                    color(255, 255, 255, 0.62),
                    color(255, 255, 255, 0.84),
                    color(255, 255, 255, 0.94),
                    color(255, 255, 255, 0.82),
                    color(15, 23, 42, 0.08),
                )
            }
        } else if dark {
            (
                from_core(surface.surface_control),
                color(0x2B, 0x31, 0x3E, 1.0),
                color(0x32, 0x39, 0x48, 1.0),
                from_core(surface.border_control),
                color(0, 0, 0, 0.24),
            )
        } else {
            (
                from_core(surface.surface_control),
                color(0xF6, 0xF8, 0xFB, 1.0),
                color(0xEB, 0xEF, 0xF5, 1.0),
                from_core(surface.border_control),
                color(15, 23, 42, 0.06),
            )
        };

        let accent_core = from_core(ap.core);
        let cta_fill = from_core(ap.cta_fill);
        let (
            seg_track_bg,
            seg_pill_top,
            seg_pill_bottom,
            seg_pill_border,
            seg_pill_specular,
            seg_pill_shadow,
        ) = if effective_glass {
            if dark {
                (
                    color(0, 0, 0, 0.24),
                    color(255, 255, 255, 0.18),
                    color(255, 255, 255, 0.10),
                    color(255, 255, 255, 0.22),
                    color(255, 255, 255, 0.22),
                    color(0, 0, 0, 0.32),
                )
            } else {
                (
                    color(15, 23, 42, 0.06),
                    color(255, 255, 255, 0.94),
                    color(255, 255, 255, 0.74),
                    color(255, 255, 255, 0.92),
                    color(255, 255, 255, 0.95),
                    color(15, 23, 42, 0.10),
                )
            }
        } else if dark {
            (
                from_core(surface.surface_subtle),
                color(0x2C, 0x32, 0x40, 1.0),
                color(0x23, 0x28, 0x33, 1.0),
                color(255, 255, 255, 0.14),
                color(255, 255, 255, 0.12),
                color(0, 0, 0, 0.26),
            )
        } else {
            (
                from_core(surface.surface_subtle),
                color(0xFF, 0xFF, 0xFF, 1.0),
                color(0xF8, 0xFA, 0xFC, 1.0),
                from_core(surface.border_control),
                color(255, 255, 255, 0.90),
                color(15, 23, 42, 0.08),
            )
        };
        let toggle_off_track = if dark {
            color(255, 255, 255, 0.18)
        } else {
            color(15, 23, 42, 0.18)
        };
        let cta_glass_top = shift_luminance(cta_fill, 0.10);
        let cta_glass_bottom = shift_luminance(cta_fill, -0.06);
        let cta_hover_top = shift_luminance(cta_fill, 0.16);
        let cta_hover_bottom = cta_fill;
        let cta_pressed = shift_luminance(cta_fill, -0.14);
        let cta_border = if dark {
            color(255, 255, 255, 0.24)
        } else {
            color(255, 255, 255, 0.34)
        };
        let cta_specular = color(255, 255, 255, if dark { 0.24 } else { 0.34 });
        let cta_shadow = with_alpha(cta_fill, if dark { 0.42 } else { 0.28 });

        Self {
            effective_glass,
            glass,
            canvas_bg: from_core(canvas_tone.base_canvas_bg(resolved)),
            glass_tint_top: tint_top,
            glass_tint_bottom: tint_bottom,
            glass_fallback_bg: from_core(surface.glass_fallback_bg),
            surface_opaque: from_core(surface.surface_opaque),
            surface_control: from_core(surface.surface_control),
            surface_subtle: from_core(surface.surface_subtle),
            surface_hover: if dark {
                color(255, 255, 255, 0.078)
            } else {
                color(15, 23, 42, 0.055)
            },
            surface_pressed: if dark {
                color(255, 255, 255, 0.125)
            } else {
                color(15, 23, 42, 0.094)
            },
            queue_row_hover: if dark {
                color(255, 255, 255, 0.039)
            } else {
                color(15, 23, 42, 0.039)
            },
            preview_stage_bg: from_core(surface.preview_stage_bg),
            checkerboard_a,
            checkerboard_b,
            glass_rim: rim,
            specular_top: specular,
            shadow_lift: sh_lift,
            shadow_contact: sh_contact,
            pill_bg: if effective_glass {
                pill_glass
            } else {
                pill_fallback
            },
            pill_border: if effective_glass {
                pill_glass_border
            } else {
                border_hairline
            },
            pill_shadow,
            glass_btn_bg: gbtn_bg,
            glass_btn_hover: gbtn_hover,
            glass_btn_pressed: gbtn_pressed,
            glass_btn_border: gbtn_border,
            glass_btn_shadow: gbtn_shadow,
            seg_track_bg,
            seg_pill_top,
            seg_pill_bottom,
            seg_pill_border,
            seg_pill_specular,
            seg_pill_shadow,
            toggle_off_track,
            cta_glass_top,
            cta_glass_bottom,
            cta_hover_top,
            cta_hover_bottom,
            cta_pressed,
            cta_border,
            cta_specular,
            cta_shadow,
            text_primary: from_core(surface.text_primary),
            text_secondary: from_core(surface.text_secondary),
            text_muted: from_core(surface.text_muted),
            border_hairline,
            border_control: from_core(surface.border_control),
            accent_core,
            cta_fill,
            on_accent: from_core(ap.on_accent),
            accent_soft_tint: from_core(ap.soft_tint),
            accent_border_tint: with_alpha(accent_core, 0.24),
            status_saved: saved,
            status_saved_pill: saved_pill,
            status_optimized: optimized,
            status_optimized_pill: optimized_pill,
            status_warning: warning,
            status_error: error,
            status_error_pill: error_pill,
        }
    }

    /// Backdrop blur radius (logical px) for the two main cards; `0` in fallback.
    #[must_use]
    pub fn card_blur(&self) -> f32 {
        if self.effective_glass {
            self.glass.blur_sigma
        } else {
            0.0
        }
    }

    /// Backdrop blur radius (logical px) for Preview Floating Pills (clamped `<= 24px`).
    #[must_use]
    pub fn pill_blur(&self) -> f32 {
        if self.effective_glass {
            self.glass.blur_sigma.min(PILL_BLUR_MAX)
        } else {
            0.0
        }
    }

    /// Vertical frosted sheen (`top brighter -> bottom more translucent`).
    #[must_use]
    pub fn sheen(&self) -> gpui::Background {
        linear_gradient(
            180.0,
            linear_color_stop(rgb_to_hsla(self.glass_tint_top), 0.0),
            linear_color_stop(rgb_to_hsla(self.glass_tint_bottom), 1.0),
        )
    }

    /// Raised-glass vertical gradient for active segmented control pills.
    #[must_use]
    pub fn seg_pill_bg(&self) -> gpui::Background {
        linear_gradient(
            180.0,
            linear_color_stop(rgb_to_hsla(self.seg_pill_top), 0.0),
            linear_color_stop(rgb_to_hsla(self.seg_pill_bottom), 1.0),
        )
    }

    /// Raised-glass vertical gradient for the primary Compress CTA button.
    #[must_use]
    pub fn cta_glass_bg(&self) -> gpui::Background {
        linear_gradient(
            180.0,
            linear_color_stop(rgb_to_hsla(self.cta_glass_top), 0.0),
            linear_color_stop(rgb_to_hsla(self.cta_glass_bottom), 1.0),
        )
    }

    /// Hover gradient for the primary Compress CTA button (zero `.opacity(< 1.0)`).
    #[must_use]
    pub fn cta_hover_bg(&self) -> gpui::Background {
        linear_gradient(
            180.0,
            linear_color_stop(rgb_to_hsla(self.cta_hover_top), 0.0),
            linear_color_stop(rgb_to_hsla(self.cta_hover_bottom), 1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(dark: bool, glass: bool, blur: f32) -> Theme {
        Theme::new(
            if dark {
                ResolvedTheme::Dark
            } else {
                ResolvedTheme::Light
            },
            AccentColor::Teal,
            CanvasTone::DeepTinted,
            glass,
            GlassParams {
                blur_sigma: blur,
                ..GlassParams::default()
            },
        )
    }

    #[test]
    fn blur_radii_follow_glass_state_and_pill_clamp() {
        assert_eq!(theme(false, true, 40.0).card_blur(), 40.0);
        assert_eq!(theme(false, true, 40.0).pill_blur(), PILL_BLUR_MAX);
        assert_eq!(theme(false, true, 10.0).pill_blur(), 10.0);
        assert_eq!(theme(true, false, 40.0).card_blur(), 0.0);
        assert_eq!(theme(true, false, 40.0).pill_blur(), 0.0);
    }

    #[test]
    fn glass_opacity_and_presets_scale_sheen_and_shadow_lift() {
        use squozi_core::SurfaceStyle;

        let transparent = Theme::new(
            ResolvedTheme::Light,
            AccentColor::Teal,
            CanvasTone::DeepTinted,
            true,
            SurfaceStyle::Transparent.glass_params(),
        );
        let frosted = Theme::new(
            ResolvedTheme::Light,
            AccentColor::Teal,
            CanvasTone::DeepTinted,
            true,
            SurfaceStyle::Frosted.glass_params(),
        );
        let solid = Theme::new(
            ResolvedTheme::Light,
            AccentColor::Teal,
            CanvasTone::DeepTinted,
            false,
            SurfaceStyle::Solid.glass_params(),
        );

        assert!(transparent.glass_tint_top.alpha < frosted.glass_tint_top.alpha);
        assert_eq!(transparent.card_blur(), 48.0);
        assert_eq!(frosted.card_blur(), 10.0);
        assert_eq!(frosted.pill_blur(), 10.0);
        assert_eq!(solid.card_blur(), 0.0);
        assert_eq!(solid.pill_blur(), 0.0);
        assert!(solid.shadow_lift.alpha > frosted.shadow_lift.alpha);
        assert!(solid.specular_top.alpha < frosted.specular_top.alpha);
    }
}
