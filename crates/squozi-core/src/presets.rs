//! Option 2 Compression Presets Truth Table, Output Format Resolution, and Metadata Modes.
//!
//! Single source of truth for JPEG (MozJPEG), PNG (`oxipng` / `quantizr`), and WebP parameters
//! (`docs/IMAGING_AND_LICENSING.md` Section 3).

use serde::{Deserialize, Serialize};

/// Supported input formats detected strictly from magic bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputFormat {
    Jpeg,
    Png,
    Webp,
    Bmp,
    Heic,
}

impl InputFormat {
    /// Human-readable short name for UI badges and logs.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Bmp => "BMP",
            Self::Heic => "HEIC",
        }
    }

    /// Canonical lowercase file extension without leading dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Heic => "heic",
        }
    }

    /// Returns `true` for input-only formats (`BMP`, `HEIC`) that always convert on output.
    #[must_use]
    pub const fn is_input_only(self) -> bool {
        matches!(self, Self::Bmp | Self::Heic)
    }

    /// Returns the matching [`TargetFormat`] when this input format is directly writable.
    #[must_use]
    pub const fn as_target_format(self) -> Option<TargetFormat> {
        match self {
            Self::Jpeg => Some(TargetFormat::Jpeg),
            Self::Png => Some(TargetFormat::Png),
            Self::Webp => Some(TargetFormat::Webp),
            Self::Bmp | Self::Heic => None,
        }
    }
}

/// Concrete writable output formats (3-format output pipeline).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetFormat {
    Jpeg,
    Png,
    Webp,
}

impl TargetFormat {
    /// Human-readable short name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
        }
    }

    /// Canonical lowercase file extension without leading dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }
}

/// User-selected output format option in Card 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum OutputFormat {
    #[default]
    KeepOriginal,
    Jpeg,
    Png,
    Webp,
}

impl OutputFormat {
    /// Resolves the concrete [`TargetFormat`] for an [`InputFormat`] using configured fallbacks.
    #[must_use]
    pub const fn resolve(self, input: InputFormat, fallbacks: FormatFallbacks) -> TargetFormat {
        match self {
            Self::Jpeg => TargetFormat::Jpeg,
            Self::Png => TargetFormat::Png,
            Self::Webp => TargetFormat::Webp,
            Self::KeepOriginal => match input {
                InputFormat::Jpeg => TargetFormat::Jpeg,
                InputFormat::Png => TargetFormat::Png,
                InputFormat::Webp => TargetFormat::Webp,
                InputFormat::Heic => fallbacks.heic,
                InputFormat::Bmp => fallbacks.bmp,
            },
        }
    }
}

/// Configurable `KeepOriginal` fallbacks for input-only formats (`HEIC`, `BMP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FormatFallbacks {
    pub heic: TargetFormat,
    pub bmp: TargetFormat,
}

impl Default for FormatFallbacks {
    fn default() -> Self {
        Self {
            heic: TargetFormat::Jpeg,
            bmp: TargetFormat::Png,
        }
    }
}

/// Execution lane context controlling latency-sensitive optimizations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExecutionMode {
    /// Full batch compression (runs `oxipng` when configured).
    #[default]
    Batch,
    /// Interactive live preview (ALWAYS skips `oxipng` regardless of PNG preset/effort).
    LivePreview,
}

/// Top-level compression preset (Option 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CompressionPreset {
    Quality,
    #[default]
    Balanced,
    Smallest,
    Custom,
}

/// Metadata retention & stripping policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MetadataMode {
    /// Default: remove GPS IFD (`0x8825`) + `exif:GPS*` XMP; retain other EXIF/XMP/IPTC + ICC.
    #[default]
    StripGps,
    /// Remove all EXIF, XMP, and IPTC; retain ICC profile only.
    StripAll,
    /// Retain EXIF (with Orientation normalized to `1`), XMP, IPTC, and ICC profile.
    KeepAll,
}

/// JPEG chroma subsampling mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ChromaSubsampling {
    #[default]
    Yuv420,
    Yuv444,
}

/// Background color used to flatten RGBA transparency when encoding to JPEG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AlphaBackground {
    #[default]
    White,
    Black,
    Custom {
        r: u8,
        g: u8,
        b: u8,
    },
}

impl AlphaBackground {
    /// Returns the `[R, G, B]` 8-bit background color.
    #[must_use]
    pub const fn to_rgb(self) -> [u8; 3] {
        match self {
            Self::White => [255, 255, 255],
            Self::Black => [0, 0, 0],
            Self::Custom { r, g, b } => [r, g, b],
        }
    }

    /// Parses `#RRGGBB` or `RRGGBB` hex strings into [`AlphaBackground::Custom`].
    #[must_use]
    pub fn parse_hex(input: &str) -> Option<Self> {
        let trimmed = input.trim().strip_prefix('#').unwrap_or(input.trim());
        if trimmed.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
        let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
        let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
        Some(Self::Custom { r, g, b })
    }

    /// Formats the background color as uppercase `#RRGGBB`.
    #[must_use]
    pub fn to_hex_string(self) -> String {
        let [r, g, b] = self.to_rgb();
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

/// Lossless PNG `oxipng` effort level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PngEffort {
    /// Skip `oxipng`.
    Fast,
    /// `oxipng` Balanced (`-o 2`).
    Balanced,
    /// `oxipng` Max (`-o 4`).
    #[default]
    Max,
}

impl PngEffort {
    /// Returns the `oxipng` preset level (`None` for `Fast`, `Some(2)` for `Balanced`, `Some(4)` for `Max`).
    #[must_use]
    pub const fn oxipng_level(self) -> Option<u8> {
        match self {
            Self::Fast => None,
            Self::Balanced => Some(2),
            Self::Max => Some(4),
        }
    }
}

/// WebP encoder effort (`method` parameter in `libwebp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum WebpEffort {
    /// Fast (`method = 2`).
    Fast,
    /// Balanced (`method = 4`).
    #[default]
    Balanced,
    /// Max (`method = 6`).
    Max,
}

impl WebpEffort {
    /// Returns the `libwebp` `method` value (`2`, `4`, or `6`).
    #[must_use]
    pub const fn method(self) -> i32 {
        match self {
            Self::Fast => 2,
            Self::Balanced => 4,
            Self::Max => 6,
        }
    }
}

/// Custom JPEG parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct JpegSettings {
    pub quality: u8,
    pub progressive: bool,
    pub subsampling: ChromaSubsampling,
    pub alpha_background: AlphaBackground,
}

impl Default for JpegSettings {
    fn default() -> Self {
        Self {
            quality: 82,
            progressive: true,
            subsampling: ChromaSubsampling::Yuv420,
            alpha_background: AlphaBackground::White,
        }
    }
}

/// Custom PNG parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PngSettings {
    pub lossy: bool,
    pub effort: PngEffort,
    pub quality: u8,
    pub dithering: bool,
}

impl Default for PngSettings {
    fn default() -> Self {
        Self {
            lossy: false,
            effort: PngEffort::Max,
            quality: 75,
            dithering: true,
        }
    }
}

/// Custom WebP parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WebpSettings {
    pub lossless: bool,
    pub quality: u8,
    pub effort: WebpEffort,
}

impl Default for WebpSettings {
    fn default() -> Self {
        Self {
            lossless: false,
            quality: 80,
            effort: WebpEffort::Balanced,
        }
    }
}

/// Unified compression settings passed to the imaging pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct CompressionSettings {
    pub preset: CompressionPreset,
    pub output_format: OutputFormat,
    pub fallbacks: FormatFallbacks,
    pub metadata_mode: MetadataMode,
    pub jpeg: JpegSettings,
    pub png: PngSettings,
    pub webp: WebpSettings,
}

/// Option B dynamic visibility state for the codec-specific controls in Card 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodecPanelVisibility {
    /// `OutputFormat::KeepOriginal` + `Quality | Balanced | Smallest`: hide codec parameters.
    Hidden,
    /// `OutputFormat::KeepOriginal` + `Custom`: show `JPEG | PNG | WebP` sub-tabs.
    Tabbed,
    /// Explicit target format (`JPEG | PNG | WebP`): always show that format's controls directly.
    Single(TargetFormat),
}

impl CompressionSettings {
    /// Computes Option B codec panel visibility for Card 2.
    #[must_use]
    pub const fn codec_panel_visibility(&self) -> CodecPanelVisibility {
        match self.output_format {
            OutputFormat::KeepOriginal => match self.preset {
                CompressionPreset::Custom => CodecPanelVisibility::Tabbed,
                CompressionPreset::Quality
                | CompressionPreset::Balanced
                | CompressionPreset::Smallest => CodecPanelVisibility::Hidden,
            },
            OutputFormat::Jpeg => CodecPanelVisibility::Single(TargetFormat::Jpeg),
            OutputFormat::Png => CodecPanelVisibility::Single(TargetFormat::Png),
            OutputFormat::Webp => CodecPanelVisibility::Single(TargetFormat::Webp),
        }
    }

    /// Resolves the target output format for the given detected [`InputFormat`].
    #[must_use]
    pub const fn resolve_target_format(&self, input: InputFormat) -> TargetFormat {
        self.output_format.resolve(input, self.fallbacks)
    }

    /// Resolves concrete JPEG parameters according to the Option 2 truth table.
    #[must_use]
    pub fn resolve_jpeg(&self) -> ResolvedJpegParams {
        resolve_jpeg_params(self.preset, self.jpeg)
    }

    /// Resolves concrete PNG parameters according to the Option 2 truth table and [`ExecutionMode`].
    #[must_use]
    pub fn resolve_png(&self, mode: ExecutionMode) -> ResolvedPngParams {
        resolve_png_params(self.preset, self.png, mode)
    }

    /// Resolves concrete WebP parameters according to the Option 2 truth table.
    #[must_use]
    pub fn resolve_webp(&self) -> ResolvedWebpParams {
        resolve_webp_params(self.preset, self.webp)
    }

    /// Snapshots the currently active preset's truth-table values into custom fields before
    /// switching to [`CompressionPreset::Custom`] so untouched controls never snap back to
    /// stale custom defaults.
    fn begin_custom_edit(&mut self) {
        if self.preset != CompressionPreset::Custom {
            self.apply_preset(self.preset);
            self.preset = CompressionPreset::Custom;
        }
    }

    pub fn set_jpeg_quality(&mut self, quality: u8) {
        self.begin_custom_edit();
        self.jpeg.quality = quality.clamp(1, 100);
    }

    pub fn set_jpeg_progressive(&mut self, progressive: bool) {
        self.begin_custom_edit();
        self.jpeg.progressive = progressive;
    }

    pub fn set_jpeg_subsampling(&mut self, subsampling: ChromaSubsampling) {
        self.begin_custom_edit();
        self.jpeg.subsampling = subsampling;
    }

    pub fn set_jpeg_alpha_background(&mut self, bg: AlphaBackground) {
        self.begin_custom_edit();
        self.jpeg.alpha_background = bg;
    }

    pub fn set_png_lossy(&mut self, lossy: bool) {
        self.begin_custom_edit();
        self.png.lossy = lossy;
    }

    pub fn set_png_effort(&mut self, effort: PngEffort) {
        self.begin_custom_edit();
        self.png.effort = effort;
    }

    pub fn set_png_quality(&mut self, quality: u8) {
        self.begin_custom_edit();
        self.png.quality = quality.clamp(1, 100);
    }

    pub fn set_png_dithering(&mut self, dithering: bool) {
        self.begin_custom_edit();
        self.png.dithering = dithering;
    }

    pub fn set_webp_lossless(&mut self, lossless: bool) {
        self.begin_custom_edit();
        self.webp.lossless = lossless;
    }

    pub fn set_webp_quality(&mut self, quality: u8) {
        self.begin_custom_edit();
        self.webp.quality = quality.clamp(1, 100);
    }

    pub fn set_webp_effort(&mut self, effort: WebpEffort) {
        self.begin_custom_edit();
        self.webp.effort = effort;
    }

    /// Applies a quick preset and syncs custom codec fields to match (for UI preset clicks).
    pub fn apply_preset(&mut self, preset: CompressionPreset) {
        self.preset = preset;
        match preset {
            CompressionPreset::Quality => {
                self.jpeg.quality = 90;
                self.jpeg.progressive = true;
                self.jpeg.subsampling = ChromaSubsampling::Yuv444;
                self.png.lossy = false;
                self.png.effort = PngEffort::Balanced;
                self.webp.lossless = false;
                self.webp.quality = 90;
                self.webp.effort = WebpEffort::Balanced;
            }
            CompressionPreset::Balanced => {
                self.jpeg.quality = 82;
                self.jpeg.progressive = true;
                self.jpeg.subsampling = ChromaSubsampling::Yuv420;
                self.png.lossy = false;
                self.png.effort = PngEffort::Max;
                self.webp.lossless = false;
                self.webp.quality = 80;
                self.webp.effort = WebpEffort::Balanced;
            }
            CompressionPreset::Smallest => {
                self.jpeg.quality = 68;
                self.jpeg.progressive = true;
                self.jpeg.subsampling = ChromaSubsampling::Yuv420;
                self.png.lossy = true;
                self.png.effort = PngEffort::Balanced;
                self.png.quality = 75;
                self.png.dithering = true;
                self.webp.lossless = false;
                self.webp.quality = 65;
                self.webp.effort = WebpEffort::Max;
            }
            CompressionPreset::Custom => {}
        }
    }
}

/// Concrete resolved JPEG encoder parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedJpegParams {
    pub quality: u8,
    pub progressive: bool,
    pub subsampling: ChromaSubsampling,
    pub alpha_background: AlphaBackground,
}

/// Concrete resolved PNG encoder parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedPngParams {
    pub lossy: bool,
    pub quality: u8,
    pub dithering_level: f32,
    /// `None` in `LivePreview` or when `PngEffort::Fast` is selected.
    pub oxipng_level: Option<u8>,
}

/// Concrete resolved WebP encoder parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedWebpParams {
    pub lossless: bool,
    pub quality: u8,
    pub effort: i32,
    pub smart_subsample: bool,
    pub alpha_quality: i32,
    /// Always `true` when `lossless == true` (preserves RGB under `alpha == 0`).
    pub exact: bool,
}

/// Resolves JPEG parameters from preset + custom settings.
#[must_use]
pub fn resolve_jpeg_params(preset: CompressionPreset, custom: JpegSettings) -> ResolvedJpegParams {
    match preset {
        CompressionPreset::Quality => ResolvedJpegParams {
            quality: 90,
            progressive: true,
            subsampling: ChromaSubsampling::Yuv444,
            alpha_background: custom.alpha_background,
        },
        CompressionPreset::Balanced => ResolvedJpegParams {
            quality: 82,
            progressive: true,
            subsampling: ChromaSubsampling::Yuv420,
            alpha_background: custom.alpha_background,
        },
        CompressionPreset::Smallest => ResolvedJpegParams {
            quality: 68,
            progressive: true,
            subsampling: ChromaSubsampling::Yuv420,
            alpha_background: custom.alpha_background,
        },
        CompressionPreset::Custom => ResolvedJpegParams {
            quality: custom.quality.clamp(1, 100),
            progressive: custom.progressive,
            subsampling: custom.subsampling,
            alpha_background: custom.alpha_background,
        },
    }
}

/// Resolves PNG parameters from preset + custom settings + execution mode.
///
/// In [`ExecutionMode::LivePreview`], `oxipng_level` is unconditionally `None`.
#[must_use]
pub fn resolve_png_params(
    preset: CompressionPreset,
    custom: PngSettings,
    mode: ExecutionMode,
) -> ResolvedPngParams {
    let mut resolved = match preset {
        CompressionPreset::Quality => ResolvedPngParams {
            lossy: false,
            quality: 100,
            dithering_level: 0.0,
            oxipng_level: Some(2),
        },
        CompressionPreset::Balanced => ResolvedPngParams {
            lossy: false,
            quality: 100,
            dithering_level: 0.0,
            oxipng_level: Some(4),
        },
        CompressionPreset::Smallest => ResolvedPngParams {
            lossy: true,
            quality: 75,
            dithering_level: 0.85,
            oxipng_level: Some(2),
        },
        CompressionPreset::Custom => {
            if custom.lossy {
                ResolvedPngParams {
                    lossy: true,
                    quality: custom.quality.clamp(1, 100),
                    dithering_level: if custom.dithering { 0.85 } else { 0.0 },
                    oxipng_level: Some(2),
                }
            } else {
                ResolvedPngParams {
                    lossy: false,
                    quality: 100,
                    dithering_level: 0.0,
                    oxipng_level: custom.effort.oxipng_level(),
                }
            }
        }
    };

    if mode == ExecutionMode::LivePreview {
        resolved.oxipng_level = None;
    }

    resolved
}

/// Resolves WebP parameters from preset + custom settings.
#[must_use]
pub fn resolve_webp_params(preset: CompressionPreset, custom: WebpSettings) -> ResolvedWebpParams {
    match preset {
        CompressionPreset::Quality => ResolvedWebpParams {
            lossless: false,
            quality: 90,
            effort: 4,
            smart_subsample: true,
            alpha_quality: 100,
            exact: false,
        },
        CompressionPreset::Balanced => ResolvedWebpParams {
            lossless: false,
            quality: 80,
            effort: 4,
            smart_subsample: true,
            alpha_quality: 90,
            exact: false,
        },
        CompressionPreset::Smallest => ResolvedWebpParams {
            lossless: false,
            quality: 65,
            effort: 6,
            smart_subsample: false,
            alpha_quality: 80,
            exact: false,
        },
        CompressionPreset::Custom => {
            if custom.lossless {
                ResolvedWebpParams {
                    lossless: true,
                    quality: 100,
                    effort: custom.effort.method(),
                    smart_subsample: false,
                    alpha_quality: 100,
                    exact: true,
                }
            } else {
                ResolvedWebpParams {
                    lossless: false,
                    quality: custom.quality.clamp(1, 100),
                    effort: custom.effort.method(),
                    smart_subsample: custom.effort != WebpEffort::Max,
                    alpha_quality: 90,
                    exact: false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_b_codec_panel_visibility_rules() {
        let mut settings = CompressionSettings::default();
        assert_eq!(
            settings.codec_panel_visibility(),
            CodecPanelVisibility::Hidden
        );

        settings.preset = CompressionPreset::Custom;
        assert_eq!(
            settings.codec_panel_visibility(),
            CodecPanelVisibility::Tabbed
        );

        settings.output_format = OutputFormat::Jpeg;
        settings.preset = CompressionPreset::Balanced;
        assert_eq!(
            settings.codec_panel_visibility(),
            CodecPanelVisibility::Single(TargetFormat::Jpeg)
        );

        settings.output_format = OutputFormat::Png;
        assert_eq!(
            settings.codec_panel_visibility(),
            CodecPanelVisibility::Single(TargetFormat::Png)
        );

        settings.output_format = OutputFormat::Webp;
        assert_eq!(
            settings.codec_panel_visibility(),
            CodecPanelVisibility::Single(TargetFormat::Webp)
        );
    }

    #[test]
    fn preset_to_custom_handoff_snapshots_truth_table_before_mutating() {
        let mut settings = CompressionSettings {
            output_format: OutputFormat::Jpeg,
            preset: CompressionPreset::Quality,
            // Deliberately stale custom values that differ from Quality preset (q=90, 4:4:4).
            jpeg: JpegSettings {
                quality: 50,
                progressive: false,
                subsampling: ChromaSubsampling::Yuv420,
                alpha_background: AlphaBackground::Black,
            },
            ..CompressionSettings::default()
        };

        // User edits only JPEG quality to 85 while on Quality preset.
        settings.set_jpeg_quality(85);
        assert_eq!(settings.preset, CompressionPreset::Custom);
        assert_eq!(settings.jpeg.quality, 85);
        // Untouched fields MUST retain Quality preset's values (4:4:4, progressive=true), NOT stale custom defaults.
        assert_eq!(settings.jpeg.subsampling, ChromaSubsampling::Yuv444);
        assert!(settings.jpeg.progressive);
        // User's alpha background choice is preserved.
        assert_eq!(settings.jpeg.alpha_background, AlphaBackground::Black);

        // Switching to Smallest syncs visible controls to Smallest truth table.
        settings.apply_preset(CompressionPreset::Smallest);
        assert_eq!(settings.preset, CompressionPreset::Smallest);
        assert_eq!(settings.jpeg.quality, 68);
        assert_eq!(settings.jpeg.subsampling, ChromaSubsampling::Yuv420);
        assert!(settings.png.lossy);
        assert_eq!(settings.png.quality, 75);
        assert_eq!(settings.webp.quality, 65);
        assert_eq!(settings.webp.effort, WebpEffort::Max);

        // Editing WebP quality while on Smallest keeps Smallest's WebP effort (Max).
        settings.set_webp_quality(70);
        assert_eq!(settings.preset, CompressionPreset::Custom);
        assert_eq!(settings.webp.quality, 70);
        assert_eq!(settings.webp.effort, WebpEffort::Max);
    }

    #[test]
    fn alpha_background_hex_roundtrip() {
        let bg = AlphaBackground::parse_hex("#1a2B3c").expect("valid hex");
        assert_eq!(
            bg,
            AlphaBackground::Custom {
                r: 0x1A,
                g: 0x2B,
                b: 0x3C
            }
        );
        assert_eq!(bg.to_hex_string(), "#1A2B3C");
        assert_eq!(
            AlphaBackground::parse_hex("FFFFFF"),
            Some(AlphaBackground::Custom {
                r: 255,
                g: 255,
                b: 255
            })
        );
        assert_eq!(AlphaBackground::parse_hex("#12345"), None);
        assert_eq!(AlphaBackground::parse_hex("#GGGGGG"), None);
    }
}
