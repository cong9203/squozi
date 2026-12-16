use serde::{Deserialize, Serialize};

/// User-selectable card surface preset (Brief #01-GPUI.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SurfaceStyle {
    /// Translucent optical glass (`15%` tint, `48px` blur, `20%` rim, `70%` shadow lift).
    Transparent,
    /// Balanced frosted glass (`50%` tint, `48px` blur, `20%` rim, `70%` shadow lift).
    #[default]
    Frosted,
    /// Opaque solid surface (`0px` blur, `10%` specular rim, `120%` shadow lift).
    Solid,
}

impl SurfaceStyle {
    /// Ordered list of all 3 supported surface styles.
    pub const ALL: [Self; 3] = [Self::Transparent, Self::Frosted, Self::Solid];

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Transparent => "Transparent",
            Self::Frosted => "Frosted",
            Self::Solid => "Solid",
        }
    }

    /// Converts from a 0-based UI segmented index (`0 = Transparent`, `1 = Frosted`, `2 = Solid`).
    #[must_use]
    pub const fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Transparent,
            2 => Self::Solid,
            _ => Self::Frosted,
        }
    }

    /// Converts to a 0-based UI segmented index.
    #[must_use]
    pub const fn to_index(self) -> i32 {
        match self {
            Self::Transparent => 0,
            Self::Frosted => 1,
            Self::Solid => 2,
        }
    }

    /// Returns `true` when this preset requests GPU `backdrop_blur`.
    #[must_use]
    pub const fn uses_blur(self) -> bool {
        !matches!(self, Self::Solid)
    }

    /// Single source of truth for the locked optical parameters of each surface preset.
    #[must_use]
    pub const fn glass_params(self) -> GlassParams {
        match self {
            Self::Transparent => GlassParams {
                blur_sigma: 48.0,
                glass_opacity: 0.15,
                glow_intensity: 0.35,
                specular_rim: 0.20,
                shadow_lift: 0.70,
            },
            Self::Frosted => GlassParams {
                blur_sigma: 48.0,
                glass_opacity: 0.50,
                glow_intensity: 0.35,
                specular_rim: 0.20,
                shadow_lift: 0.70,
            },
            Self::Solid => GlassParams {
                blur_sigma: 0.0,
                glass_opacity: 0.90,
                glow_intensity: 0.35,
                specular_rim: 0.10,
                shadow_lift: 1.20,
            },
        }
    }
}

/// Locked macOS/Prism-inspired Raised Luminous Glass parameters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GlassParams {
    /// GPU `backdrop_blur` radius in logical px (`0.0..=48.0`, `48.0` for glass, `0.0` for solid).
    /// Preview Floating Pills clamp this to `24px`.
    pub blur_sigma: f32,
    /// Translucent glass tint opacity (`0.10..=0.90`; `0.15` Transparent, `0.50` Frosted).
    /// Scales the vertical sheen stops proportionally (Light `0.80 -> 0.62`, Dark `0.66 -> 0.56` at `0.72`).
    pub glass_opacity: f32,
    /// Layer 0 ambient accent glow peak opacity (`0.05..=0.60`, locked `0.35`).
    pub glow_intensity: f32,
    /// Luminous white outer glass rim and top-lit inner bevel strength (`0.05..=1.00`; `0.20` glass, `0.10` solid).
    pub specular_rim: f32,
    /// Dual elevation shadow multiplier for tight contact + wide lift shadows (`0.20..=2.00`; `0.70` glass, `1.20` solid).
    pub shadow_lift: f32,
}

impl Default for GlassParams {
    fn default() -> Self {
        SurfaceStyle::Frosted.glass_params()
    }
}

/// Quantized equality/hash key covering all 5 [`GlassParams`] fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlassParamsKey {
    pub blur_sigma_x10: u16,
    pub glass_opacity_x1000: u16,
    pub glow_intensity_x1000: u16,
    pub specular_rim_x1000: u16,
    pub shadow_lift_x1000: u16,
}

fn clamp_or_default(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if !value.is_finite() {
        return fallback;
    }
    value.clamp(min, max)
}

impl GlassParams {
    pub const BLUR_MIN: f32 = 0.0;
    pub const BLUR_MAX: f32 = 48.0;
    pub const OPACITY_MIN: f32 = 0.10;
    pub const OPACITY_MAX: f32 = 0.90;
    pub const GLOW_MIN: f32 = 0.05;
    pub const GLOW_MAX: f32 = 0.60;
    pub const SPECULAR_MIN: f32 = 0.05;
    pub const SPECULAR_MAX: f32 = 1.00;
    pub const SHADOW_LIFT_MIN: f32 = 0.20;
    pub const SHADOW_LIFT_MAX: f32 = 2.00;

    /// Clamps every parameter strictly into its valid range, replacing non-finite inputs
    /// with defaults.
    #[must_use]
    pub fn clamped(self) -> Self {
        let def = Self::default();
        Self {
            blur_sigma: clamp_or_default(
                self.blur_sigma,
                Self::BLUR_MIN,
                Self::BLUR_MAX,
                def.blur_sigma,
            ),
            glass_opacity: clamp_or_default(
                self.glass_opacity,
                Self::OPACITY_MIN,
                Self::OPACITY_MAX,
                def.glass_opacity,
            ),
            glow_intensity: clamp_or_default(
                self.glow_intensity,
                Self::GLOW_MIN,
                Self::GLOW_MAX,
                def.glow_intensity,
            ),
            specular_rim: clamp_or_default(
                self.specular_rim,
                Self::SPECULAR_MIN,
                Self::SPECULAR_MAX,
                def.specular_rim,
            ),
            shadow_lift: clamp_or_default(
                self.shadow_lift,
                Self::SHADOW_LIFT_MIN,
                Self::SHADOW_LIFT_MAX,
                def.shadow_lift,
            ),
        }
    }

    /// Returns a deterministic quantized cache key covering all 5 parameters.
    #[must_use]
    pub fn cache_key(self) -> GlassParamsKey {
        let c = self.clamped();
        GlassParamsKey {
            blur_sigma_x10: (c.blur_sigma * 10.0).round() as u16,
            glass_opacity_x1000: (c.glass_opacity * 1000.0).round() as u16,
            glow_intensity_x1000: (c.glow_intensity * 1000.0).round() as u16,
            specular_rim_x1000: (c.specular_rim * 1000.0).round() as u16,
            shadow_lift_x1000: (c.shadow_lift * 1000.0).round() as u16,
        }
    }
}

/// Inputs describing app preference and OS backdrop capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BackdropEnvironment {
    pub surface_style: SurfaceStyle,
    pub is_win11: bool,
    pub os_transparency_enabled: bool,
}

/// Resolved Hybrid Frosted Glass status matching the 5-row fallback matrix
/// in `docs/GLASS_RENDERING.md` Section 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackdropStatus {
    /// Glass preset (`Transparent`/`Frosted`) + Windows 11 + `EnableTransparency == 1`.
    ActiveWin11HybridGlass,
    /// Glass preset + Windows 11 + `EnableTransparency == 0` (falls back to `Solid`).
    FallbackWin11TransparencyDisabled,
    /// Glass preset + Windows 10 + `EnableTransparency == 1`.
    ActiveWin10Compatible,
    /// Glass preset + Windows 10 + `EnableTransparency == 0` (falls back to `Solid`).
    FallbackWin10TransparencyDisabled,
    /// `SurfaceStyle::Solid` selected by user (any OS environment).
    DisabledByAppSetting,
}

impl BackdropStatus {
    /// Evaluates the exact 5-row fallback matrix.
    #[must_use]
    pub const fn resolve(env: BackdropEnvironment) -> Self {
        if !env.surface_style.uses_blur() {
            return Self::DisabledByAppSetting;
        }
        match (env.is_win11, env.os_transparency_enabled) {
            (true, true) => Self::ActiveWin11HybridGlass,
            (true, false) => Self::FallbackWin11TransparencyDisabled,
            (false, true) => Self::ActiveWin10Compatible,
            (false, false) => Self::FallbackWin10TransparencyDisabled,
        }
    }

    /// Returns `true` when GPU `backdrop_blur` frosted glass is active.
    #[must_use]
    pub const fn is_glass_active(self) -> bool {
        matches!(
            self,
            Self::ActiveWin11HybridGlass | Self::ActiveWin10Compatible
        )
    }

    /// Resolves the effective [`SurfaceStyle`] after applying OS transparency fallback.
    ///
    /// When OS Transparency is disabled (`is_glass_active() == false`), `Transparent` and
    /// `Frosted` automatically fall back 1:1 to [`SurfaceStyle::Solid`].
    #[must_use]
    pub const fn effective_surface(self, requested: SurfaceStyle) -> SurfaceStyle {
        if self.is_glass_active() {
            requested
        } else {
            SurfaceStyle::Solid
        }
    }

    /// Exact status label defined in `docs/GLASS_RENDERING.md` Section 3.
    #[must_use]
    pub const fn status_label(self) -> &'static str {
        match self {
            Self::ActiveWin11HybridGlass => "Active (Windows 11 Hybrid Glass)",
            Self::FallbackWin11TransparencyDisabled | Self::FallbackWin10TransparencyDisabled => {
                "Backdrop Fallback (Windows Transparency Effects disabled)"
            }
            Self::ActiveWin10Compatible => "Active (Windows 10 Compatible Backdrop)",
            Self::DisabledByAppSetting => "Solid Surface (Disabled by app setting)",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_style_locked_presets_and_indexing() {
        assert_eq!(SurfaceStyle::default(), SurfaceStyle::Frosted);
        assert_eq!(SurfaceStyle::Transparent.to_index(), 0);
        assert_eq!(SurfaceStyle::Frosted.to_index(), 1);
        assert_eq!(SurfaceStyle::Solid.to_index(), 2);
        assert_eq!(SurfaceStyle::from_index(0), SurfaceStyle::Transparent);
        assert_eq!(SurfaceStyle::from_index(1), SurfaceStyle::Frosted);
        assert_eq!(SurfaceStyle::from_index(2), SurfaceStyle::Solid);
        assert_eq!(SurfaceStyle::from_index(99), SurfaceStyle::Frosted);

        let transparent = SurfaceStyle::Transparent.glass_params();
        assert!(SurfaceStyle::Transparent.uses_blur());
        assert_eq!(transparent.glass_opacity, 0.15);
        assert_eq!(transparent.specular_rim, 0.20);
        assert_eq!(transparent.glow_intensity, 0.35);
        assert_eq!(transparent.shadow_lift, 0.70);
        assert_eq!(transparent.blur_sigma, 48.0);

        let frosted = SurfaceStyle::Frosted.glass_params();
        assert!(SurfaceStyle::Frosted.uses_blur());
        assert_eq!(frosted.glass_opacity, 0.50);
        assert_eq!(frosted.specular_rim, 0.20);
        assert_eq!(frosted.glow_intensity, 0.35);
        assert_eq!(frosted.shadow_lift, 0.70);
        assert_eq!(frosted.blur_sigma, 48.0);
        assert_eq!(GlassParams::default(), frosted);

        let solid = SurfaceStyle::Solid.glass_params();
        assert!(!SurfaceStyle::Solid.uses_blur());
        assert_eq!(solid.specular_rim, 0.10);
        assert_eq!(solid.glow_intensity, 0.35);
        assert_eq!(solid.shadow_lift, 1.20);
        assert_eq!(solid.blur_sigma, 0.0);
    }

    #[test]
    fn backdrop_status_matrix() {
        for style in [SurfaceStyle::Transparent, SurfaceStyle::Frosted] {
            // 1. Glass preset + Win 11 + Transparency On
            let s1 = BackdropStatus::resolve(BackdropEnvironment {
                surface_style: style,
                is_win11: true,
                os_transparency_enabled: true,
            });
            assert_eq!(s1, BackdropStatus::ActiveWin11HybridGlass);
            assert!(s1.is_glass_active());
            assert_eq!(s1.effective_surface(style), style);
            assert_eq!(s1.status_label(), "Active (Windows 11 Hybrid Glass)");

            // 2. Glass preset + Win 11 + Transparency Off -> falls back 1:1 to Solid
            let s2 = BackdropStatus::resolve(BackdropEnvironment {
                surface_style: style,
                is_win11: true,
                os_transparency_enabled: false,
            });
            assert_eq!(s2, BackdropStatus::FallbackWin11TransparencyDisabled);
            assert!(!s2.is_glass_active());
            assert_eq!(s2.effective_surface(style), SurfaceStyle::Solid);
            assert_eq!(
                s2.effective_surface(style).glass_params(),
                SurfaceStyle::Solid.glass_params()
            );
            assert_eq!(
                s2.status_label(),
                "Backdrop Fallback (Windows Transparency Effects disabled)"
            );

            // 3. Glass preset + Win 10 + Transparency On
            let s3 = BackdropStatus::resolve(BackdropEnvironment {
                surface_style: style,
                is_win11: false,
                os_transparency_enabled: true,
            });
            assert_eq!(s3, BackdropStatus::ActiveWin10Compatible);
            assert!(s3.is_glass_active());
            assert_eq!(s3.effective_surface(style), style);
            assert_eq!(s3.status_label(), "Active (Windows 10 Compatible Backdrop)");

            // 4. Glass preset + Win 10 + Transparency Off -> falls back 1:1 to Solid
            let s4 = BackdropStatus::resolve(BackdropEnvironment {
                surface_style: style,
                is_win11: false,
                os_transparency_enabled: false,
            });
            assert_eq!(s4, BackdropStatus::FallbackWin10TransparencyDisabled);
            assert!(!s4.is_glass_active());
            assert_eq!(s4.effective_surface(style), SurfaceStyle::Solid);
            assert_eq!(
                s4.status_label(),
                "Backdrop Fallback (Windows Transparency Effects disabled)"
            );
        }

        // 5. Solid + Any OS environment
        for is_win11 in [true, false] {
            for os_transparency_enabled in [true, false] {
                let s5 = BackdropStatus::resolve(BackdropEnvironment {
                    surface_style: SurfaceStyle::Solid,
                    is_win11,
                    os_transparency_enabled,
                });
                assert_eq!(s5, BackdropStatus::DisabledByAppSetting);
                assert!(!s5.is_glass_active());
                assert_eq!(
                    s5.effective_surface(SurfaceStyle::Solid),
                    SurfaceStyle::Solid
                );
                assert_eq!(s5.status_label(), "Solid Surface (Disabled by app setting)");
            }
        }
    }

    #[test]
    fn glass_params_clamping() {
        let clamped = GlassParams {
            blur_sigma: 200.0,
            glass_opacity: -1.0,
            glow_intensity: 5.0,
            specular_rim: 0.0,
            shadow_lift: f32::INFINITY,
        }
        .clamped();

        assert_eq!(clamped.blur_sigma, GlassParams::BLUR_MAX);
        assert_eq!(clamped.glass_opacity, GlassParams::OPACITY_MIN);
        assert_eq!(clamped.glow_intensity, GlassParams::GLOW_MAX);
        assert_eq!(clamped.specular_rim, GlassParams::SPECULAR_MIN);
        assert_eq!(clamped.shadow_lift, GlassParams::default().shadow_lift);

        let base = GlassParams::default();
        assert_eq!(base.blur_sigma, 48.0);
        assert_eq!(base.glass_opacity, 0.50);
        assert_eq!(base.specular_rim, 0.20);
        assert_eq!(base.shadow_lift, 0.70);

        let base_key = base.cache_key();

        let variants = [
            GlassParams {
                blur_sigma: 16.0,
                ..base
            },
            GlassParams {
                glass_opacity: 0.15,
                ..base
            },
            GlassParams {
                glow_intensity: 0.45,
                ..base
            },
            GlassParams {
                specular_rim: 0.10,
                ..base
            },
            GlassParams {
                shadow_lift: 1.20,
                ..base
            },
        ];
        for variant in variants {
            assert_ne!(variant.cache_key(), base_key);
        }

        let nan = GlassParams {
            blur_sigma: f32::NAN,
            ..base
        }
        .clamped();
        assert_eq!(nan.blur_sigma, base.blur_sigma);

        // Verify 0px blur and 0.10 minimum opacity are accepted cleanly.
        let zero_blur = GlassParams {
            blur_sigma: 0.0,
            glass_opacity: 0.10,
            ..base
        }
        .clamped();
        assert_eq!(zero_blur.blur_sigma, 0.0);
        assert_eq!(zero_blur.glass_opacity, 0.10);
    }
}
