//! Pure-Rust core domain logic for Squozi.
//!
//! This crate has zero dependencies on `gpui`, or Win32 GUI APIs.

pub mod backdrop;
pub mod batch;
pub mod error;
pub mod imaging;
pub mod presets;
pub mod settings;
pub mod state;
pub mod theme;
pub mod workspace;

pub use backdrop::{
    BackdropEnvironment, BackdropStatus, GlassParams, GlassParamsKey, SurfaceStyle,
};
pub use batch::{
    BatchItemOutcome, DestinationRegistry, ResolvedOutputTarget, default_batch_workers,
    default_batch_workers_for_cpus, max_allowed_workers, max_allowed_workers_for_cpus,
    process_batch_item, process_batch_item_with_policy_and_recycler,
    process_batch_item_with_recycler, resolve_output_target, sanitize_filename_suffix,
    sanitize_subfolder_name, write_bytes_atomically,
};
pub use error::{CoreError, SquoziError};
pub use imaging::{
    CompressionOutput, DecodedImage, PixelBuffer, RawMetadata, compress_bytes, decode_image,
    detect_format, encode_image,
};
pub use presets::{
    AlphaBackground, ChromaSubsampling, CodecPanelVisibility, CompressionPreset,
    CompressionSettings, ExecutionMode, FormatFallbacks, InputFormat, JpegSettings, MetadataMode,
    OutputFormat, PngEffort, PngSettings, ResolvedJpegParams, ResolvedPngParams,
    ResolvedWebpParams, TargetFormat, WebpEffort, WebpSettings, resolve_jpeg_params,
    resolve_png_params, resolve_webp_params,
};
pub use settings::{
    AppSettings, ExistingFilePolicy, SavedWindowBounds, SettingsLoadResult, SettingsMode,
    SettingsPaths, load_settings, resolve_settings_paths, resolve_settings_paths_from,
    save_settings,
};
pub use state::{
    CtaKind, CtaState, DEFAULT_FILENAME_SUFFIX, DEFAULT_SUBFOLDER_NAME, OutputMode, OutputModeKind,
    QueueItemStatus, compute_cta_state, format_bytes, format_savings_delta,
};
pub use theme::{
    AccentColor, AccentPalette, CanvasTone, ResolvedTheme, RgbaColor, SurfacePalette, ThemeMode,
};
pub use workspace::{
    DEFAULT_QUEUE_WIDTH, MAX_QUEUE_WIDTH, MIN_QUEUE_WIDTH, QueueViewMode, WorkspacePanelState,
    compute_preview_fit_scale,
};
