use serde::{Deserialize, Serialize};

/// User-selected theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

impl ThemeMode {
    /// Resolves the active Light/Dark polarity using the current OS dark-mode flag.
    #[must_use]
    pub const fn resolve(self, system_is_dark: bool) -> ResolvedTheme {
        match self {
            Self::Light => ResolvedTheme::Light,
            Self::Dark => ResolvedTheme::Dark,
            Self::System => {
                if system_is_dark {
                    ResolvedTheme::Dark
                } else {
                    ResolvedTheme::Light
                }
            }
        }
    }

    /// Converts from a 0-based UI segmented index (`0 = Light`, `1 = Dark`, `2 = System`).
    #[must_use]
    pub const fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Light,
            1 => Self::Dark,
            _ => Self::System,
        }
    }

    /// Converts to a 0-based UI segmented index.
    #[must_use]
    pub const fn to_index(self) -> i32 {
        match self {
            Self::Light => 0,
            Self::Dark => 1,
            Self::System => 2,
        }
    }
}

/// Concrete resolved polarity after evaluating [`ThemeMode::System`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResolvedTheme {
    Light,
    Dark,
}

impl ResolvedTheme {
    #[must_use]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// Layer 0 window canvas tone preset (Brief #01.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CanvasTone {
    /// Original subtle canvas (`#F3F5F8` Light / `#0F1115` Dark).
    Subtle,
    /// Deeper optical canvas tray (`#E4E8F0` + 4% accent wash Light / `#090B0F` Dark).
    #[default]
    DeepTinted,
}

impl CanvasTone {
    /// Converts from a 0-based UI segmented index (`0 = Subtle`, `1 = Deep Tinted`).
    #[must_use]
    pub const fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Subtle,
            _ => Self::DeepTinted,
        }
    }

    /// Converts to a 0-based UI segmented index.
    #[must_use]
    pub const fn to_index(self) -> i32 {
        match self {
            Self::Subtle => 0,
            Self::DeepTinted => 1,
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Subtle => "Subtle",
            Self::DeepTinted => "Deep Tinted",
        }
    }

    /// Base canvas fill color prior to uniform accent wash and ambient lighting.
    #[must_use]
    pub const fn base_canvas_bg(self, theme: ResolvedTheme) -> RgbaColor {
        match (self, theme) {
            (Self::Subtle, ResolvedTheme::Light) => RgbaColor::rgb(0xF3, 0xF5, 0xF8),
            (Self::Subtle, ResolvedTheme::Dark) => RgbaColor::rgb(0x0F, 0x11, 0x15),
            (Self::DeepTinted, ResolvedTheme::Light) => RgbaColor::rgb(0xE4, 0xE8, 0xF0),
            (Self::DeepTinted, ResolvedTheme::Dark) => RgbaColor::rgb(0x09, 0x0B, 0x0F),
        }
    }

    /// Uniform current-accent wash blended into the base canvas tray.
    #[must_use]
    pub const fn accent_wash_alpha(self, theme: ResolvedTheme) -> f32 {
        match (self, theme) {
            (Self::DeepTinted, ResolvedTheme::Light) => 0.04,
            _ => 0.0,
        }
    }
}

/// 8-bit sRGBA color token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Returns RGB components normalized to `[0.0, 1.0]`.
    #[must_use]
    pub fn to_rgb_f32(self) -> [f32; 3] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
        ]
    }
}

/// The 7 WCAG AA-verified Squozi accent colors (`docs/DESIGN_SYSTEM.md` Section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AccentColor {
    #[default]
    Teal,
    OceanBlue,
    Indigo,
    Emerald,
    Coral,
    Graphite,
    Amber,
}

impl AccentColor {
    /// Ordered list of all 7 supported accents.
    pub const ALL: [Self; 7] = [
        Self::Teal,
        Self::OceanBlue,
        Self::Indigo,
        Self::Emerald,
        Self::Coral,
        Self::Graphite,
        Self::Amber,
    ];

    /// Human-readable label shown in UI controls.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Teal => "Teal",
            Self::OceanBlue => "Ocean Blue",
            Self::Indigo => "Indigo",
            Self::Emerald => "Emerald",
            Self::Coral => "Coral",
            Self::Graphite => "Graphite",
            Self::Amber => "Amber",
        }
    }

    /// Converts from a 0-based accent index (`0..=6`), defaulting to [`Self::Teal`].
    #[must_use]
    pub const fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Teal,
            1 => Self::OceanBlue,
            2 => Self::Indigo,
            3 => Self::Emerald,
            4 => Self::Coral,
            5 => Self::Graphite,
            6 => Self::Amber,
            _ => Self::Teal,
        }
    }

    /// Converts to a 0-based accent index (`0..=6`).
    #[must_use]
    pub const fn to_index(self) -> i32 {
        match self {
            Self::Teal => 0,
            Self::OceanBlue => 1,
            Self::Indigo => 2,
            Self::Emerald => 3,
            Self::Coral => 4,
            Self::Graphite => 5,
            Self::Amber => 6,
        }
    }

    /// Returns the separated `accent-core`, WCAG AA `cta-fill`, `on-accent`, and `soft-tint`.
    #[must_use]
    pub const fn palette(self, theme: ResolvedTheme) -> AccentPalette {
        match (self, theme) {
            (Self::Teal, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0x05, 0xAB, 0xA3),
                cta_fill: RgbaColor::rgb(0x04, 0x7E, 0x78),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(5, 171, 163, 31),
            },
            (Self::Teal, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0x05, 0xAB, 0xA3),
                cta_fill: RgbaColor::rgb(0x05, 0xAB, 0xA3),
                on_accent: RgbaColor::rgb(0x04, 0x1B, 0x1A),
                soft_tint: RgbaColor::rgba(5, 171, 163, 31),
            },
            (Self::OceanBlue, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0x3B, 0x82, 0xF6),
                cta_fill: RgbaColor::rgb(0x25, 0x63, 0xEB),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(59, 130, 246, 31),
            },
            (Self::OceanBlue, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0x3B, 0x82, 0xF6),
                cta_fill: RgbaColor::rgb(0x5B, 0x9B, 0xF8),
                on_accent: RgbaColor::rgb(0x07, 0x15, 0x2B),
                soft_tint: RgbaColor::rgba(59, 130, 246, 31),
            },
            (Self::Indigo, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0x63, 0x66, 0xF1),
                cta_fill: RgbaColor::rgb(0x4F, 0x46, 0xE5),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(99, 102, 241, 31),
            },
            (Self::Indigo, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0x63, 0x66, 0xF1),
                cta_fill: RgbaColor::rgb(0x81, 0x8C, 0xF8),
                on_accent: RgbaColor::rgb(0x0E, 0x10, 0x33),
                soft_tint: RgbaColor::rgba(99, 102, 241, 31),
            },
            (Self::Emerald, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0x10, 0xB9, 0x81),
                cta_fill: RgbaColor::rgb(0x05, 0x7A, 0x55),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(16, 185, 129, 31),
            },
            (Self::Emerald, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0x10, 0xB9, 0x81),
                cta_fill: RgbaColor::rgb(0x10, 0xB9, 0x81),
                on_accent: RgbaColor::rgb(0x04, 0x1F, 0x16),
                soft_tint: RgbaColor::rgba(16, 185, 129, 31),
            },
            (Self::Coral, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0xEF, 0x64, 0x57),
                cta_fill: RgbaColor::rgb(0xC9, 0x40, 0x32),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(239, 100, 87, 31),
            },
            (Self::Coral, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0xEF, 0x64, 0x57),
                cta_fill: RgbaColor::rgb(0xF2, 0x71, 0x63),
                on_accent: RgbaColor::rgb(0x29, 0x0B, 0x08),
                soft_tint: RgbaColor::rgba(239, 100, 87, 31),
            },
            (Self::Graphite, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0x64, 0x74, 0x8B),
                cta_fill: RgbaColor::rgb(0x37, 0x41, 0x51),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(100, 116, 139, 36),
            },
            (Self::Graphite, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0x64, 0x74, 0x8B),
                cta_fill: RgbaColor::rgb(0xE5, 0xE7, 0xEB),
                on_accent: RgbaColor::rgb(0x11, 0x18, 0x27),
                soft_tint: RgbaColor::rgba(100, 116, 139, 36),
            },
            (Self::Amber, ResolvedTheme::Light) => AccentPalette {
                core: RgbaColor::rgb(0xF5, 0x9E, 0x0B),
                cta_fill: RgbaColor::rgb(0xB4, 0x53, 0x09),
                on_accent: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                soft_tint: RgbaColor::rgba(245, 158, 11, 36),
            },
            (Self::Amber, ResolvedTheme::Dark) => AccentPalette {
                core: RgbaColor::rgb(0xF5, 0x9E, 0x0B),
                cta_fill: RgbaColor::rgb(0xF5, 0x9E, 0x0B),
                on_accent: RgbaColor::rgb(0x24, 0x14, 0x03),
                soft_tint: RgbaColor::rgba(245, 158, 11, 36),
            },
        }
    }
}

/// Resolved accent tokens for a specific theme polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccentPalette {
    pub core: RgbaColor,
    pub cta_fill: RgbaColor,
    pub on_accent: RgbaColor,
    pub soft_tint: RgbaColor,
}

/// Resolved surface, border, and text palette for a theme polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfacePalette {
    pub canvas_bg: RgbaColor,
    pub glass_tint: RgbaColor,
    pub glass_border: RgbaColor,
    pub glass_fallback_bg: RgbaColor,
    pub surface_opaque: RgbaColor,
    pub surface_control: RgbaColor,
    pub surface_subtle: RgbaColor,
    pub preview_stage_bg: RgbaColor,
    pub text_primary: RgbaColor,
    pub text_secondary: RgbaColor,
    pub text_muted: RgbaColor,
    pub border_hairline: RgbaColor,
    pub border_control: RgbaColor,
}

impl SurfacePalette {
    #[must_use]
    pub const fn for_theme(theme: ResolvedTheme) -> Self {
        match theme {
            ResolvedTheme::Light => Self {
                canvas_bg: RgbaColor::rgb(0xF3, 0xF5, 0xF8),
                glass_tint: RgbaColor::rgba(255, 255, 255, 143),
                glass_border: RgbaColor::rgba(15, 23, 42, 26),
                glass_fallback_bg: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                surface_opaque: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                surface_control: RgbaColor::rgb(0xFF, 0xFF, 0xFF),
                surface_subtle: RgbaColor::rgb(0xEE, 0xF1, 0xF6),
                preview_stage_bg: RgbaColor::rgb(0xE6, 0xE9, 0xEE),
                text_primary: RgbaColor::rgb(0x11, 0x18, 0x27),
                text_secondary: RgbaColor::rgb(0x4B, 0x55, 0x63),
                text_muted: RgbaColor::rgb(0x5C, 0x66, 0x75),
                border_hairline: RgbaColor::rgba(15, 23, 42, 20),
                border_control: RgbaColor::rgba(15, 23, 42, 36),
            },
            ResolvedTheme::Dark => Self {
                canvas_bg: RgbaColor::rgb(0x0F, 0x11, 0x15),
                glass_tint: RgbaColor::rgba(24, 27, 34, 138),
                glass_border: RgbaColor::rgba(255, 255, 255, 31),
                glass_fallback_bg: RgbaColor::rgb(0x18, 0x1B, 0x22),
                surface_opaque: RgbaColor::rgb(0x1C, 0x20, 0x28),
                surface_control: RgbaColor::rgb(0x23, 0x28, 0x33),
                surface_subtle: RgbaColor::rgb(0x14, 0x17, 0x1E),
                preview_stage_bg: RgbaColor::rgb(0x0B, 0x0D, 0x11),
                text_primary: RgbaColor::rgb(0xF3, 0xF4, 0xF6),
                text_secondary: RgbaColor::rgb(0xA1, 0xA9, 0xB8),
                text_muted: RgbaColor::rgb(0x82, 0x8B, 0x9C),
                border_hairline: RgbaColor::rgba(255, 255, 255, 20),
                border_control: RgbaColor::rgba(255, 255, 255, 36),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn relative_luminance(c: RgbaColor) -> f64 {
        fn channel(v: u8) -> f64 {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    fn contrast_ratio(a: RgbaColor, b: RgbaColor) -> f64 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn accent_and_theme_resolution() {
        assert_eq!(ThemeMode::Light.resolve(true), ResolvedTheme::Light);
        assert_eq!(ThemeMode::Dark.resolve(false), ResolvedTheme::Dark);
        assert_eq!(ThemeMode::System.resolve(false), ResolvedTheme::Light);
        assert_eq!(ThemeMode::System.resolve(true), ResolvedTheme::Dark);

        let mut light_cores = HashSet::new();
        let mut light_ctas = HashSet::new();
        let mut dark_ctas = HashSet::new();

        for accent in AccentColor::ALL {
            let light = accent.palette(ResolvedTheme::Light);
            let dark = accent.palette(ResolvedTheme::Dark);

            assert!(light_cores.insert(light.core));
            assert!(light_ctas.insert(light.cta_fill));
            assert!(dark_ctas.insert(dark.cta_fill));
            assert_eq!(light.core, dark.core);

            // Verify WCAG AA (>= 4.5:1) contrast for every CTA fill vs on-accent text.
            let light_ratio = contrast_ratio(light.cta_fill, light.on_accent);
            let dark_ratio = contrast_ratio(dark.cta_fill, dark.on_accent);
            assert!(
                light_ratio >= 4.5,
                "{:?} Light CTA contrast {light_ratio:.2} < 4.5",
                accent
            );
            assert!(
                dark_ratio >= 4.5,
                "{:?} Dark CTA contrast {dark_ratio:.2} < 4.5",
                accent
            );
        }

        assert_eq!(light_cores.len(), 7);
        assert_eq!(light_ctas.len(), 7);
        assert_eq!(dark_ctas.len(), 7);
    }

    #[test]
    fn canvas_tone_resolution_and_colors() {
        assert_eq!(CanvasTone::default(), CanvasTone::DeepTinted);
        assert_eq!(CanvasTone::Subtle.to_index(), 0);
        assert_eq!(CanvasTone::DeepTinted.to_index(), 1);
        assert_eq!(CanvasTone::from_index(0), CanvasTone::Subtle);
        assert_eq!(CanvasTone::from_index(1), CanvasTone::DeepTinted);
        assert_eq!(CanvasTone::from_index(99), CanvasTone::DeepTinted);

        assert_eq!(
            CanvasTone::Subtle.base_canvas_bg(ResolvedTheme::Light),
            RgbaColor::rgb(0xF3, 0xF5, 0xF8)
        );
        assert_eq!(
            CanvasTone::Subtle.base_canvas_bg(ResolvedTheme::Dark),
            RgbaColor::rgb(0x0F, 0x11, 0x15)
        );
        assert_eq!(
            CanvasTone::DeepTinted.base_canvas_bg(ResolvedTheme::Light),
            RgbaColor::rgb(0xE4, 0xE8, 0xF0)
        );
        assert_eq!(
            CanvasTone::DeepTinted.base_canvas_bg(ResolvedTheme::Dark),
            RgbaColor::rgb(0x09, 0x0B, 0x0F)
        );

        assert!(
            (CanvasTone::DeepTinted.accent_wash_alpha(ResolvedTheme::Light) - 0.04).abs()
                < f32::EPSILON
        );
        assert_eq!(
            CanvasTone::DeepTinted.accent_wash_alpha(ResolvedTheme::Dark),
            0.0
        );
        assert_eq!(
            CanvasTone::Subtle.accent_wash_alpha(ResolvedTheme::Light),
            0.0
        );
        assert_eq!(
            CanvasTone::Subtle.accent_wash_alpha(ResolvedTheme::Dark),
            0.0
        );
    }
}
