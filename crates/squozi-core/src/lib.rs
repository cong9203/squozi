//! Pure-Rust core domain logic for Squozi.
//!
//! This crate has zero dependencies on `gpui`, or Win32 GUI APIs.

pub mod backdrop;
pub mod error;
pub mod theme;
pub mod workspace;

pub use backdrop::{
    BackdropEnvironment, BackdropStatus, GlassParams, GlassParamsKey, SurfaceStyle,
};
pub use error::SquoziError;
pub use theme::{
    AccentColor, AccentPalette, CanvasTone, ResolvedTheme, RgbaColor, SurfacePalette, ThemeMode,
};
pub use workspace::{
    DEFAULT_QUEUE_WIDTH, MAX_QUEUE_WIDTH, MIN_QUEUE_WIDTH, QueueViewMode, WorkspacePanelState,
    compute_preview_fit_scale,
};
