use thiserror::Error;

/// Typed domain and platform errors for Squozi.
#[derive(Debug, Error)]
pub enum SquoziError {
    /// Failed to initialize or select the UI backend/renderer.
    #[error("failed to initialize UI backend: {0}")]
    BackendInit(String),

    /// Failed to configure native Windows integration (registry, OS version, icon resources).
    #[error("Windows platform error: {0}")]
    Platform(String),

    /// Attempted an invalid workspace layout transition.
    #[error("invalid workspace state transition: {0}")]
    InvalidState(String),

    /// Invalid or unsupported backdrop dimensions or rendering error.
    #[error("backdrop rendering error: {0}")]
    Backdrop(String),

    /// Failed to load or decode an embedded or on-disk asset.
    #[error("asset error: {0}")]
    Asset(String),
}
