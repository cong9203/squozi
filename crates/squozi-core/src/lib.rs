//! Pure-Rust core domain logic for Squozi.
//!
//! This crate has zero dependencies on `gpui`, or Win32 GUI APIs.

pub mod backdrop;
pub mod error;
pub mod imaging;
pub mod presets;
pub mod theme;
pub mod workspace;

pub use backdrop::{
    BackdropEnvironment, BackdropStatus, GlassParams, GlassParamsKey, SurfaceStyle,
};
pub use error::{CoreError, SquoziError};
pub use imaging::{
    CompressionOutput, DecodedImage, PixelBuffer, RawMetadata, compress_bytes, decode_image,
    detect_format, encode_image,
};
pub use presets::{
    AlphaBackground, ChromaSubsampling, CompressionPreset, CompressionSettings, ExecutionMode,
    FormatFallbacks, InputFormat, JpegSettings, MetadataMode, OutputFormat, PngEffort, PngSettings,
    ResolvedJpegParams, ResolvedPngParams, ResolvedWebpParams, TargetFormat, WebpEffort,
    WebpSettings, resolve_jpeg_params, resolve_png_params, resolve_webp_params,
};
pub use theme::{
    AccentColor, AccentPalette, CanvasTone, ResolvedTheme, RgbaColor, SurfacePalette, ThemeMode,
};
pub use workspace::{
    DEFAULT_QUEUE_WIDTH, MAX_QUEUE_WIDTH, MIN_QUEUE_WIDTH, QueueViewMode, WorkspacePanelState,
    compute_preview_fit_scale,
};
