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

impl CompressionSettings {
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
