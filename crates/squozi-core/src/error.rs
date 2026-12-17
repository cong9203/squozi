use thiserror::Error;

/// Typed domain, imaging, metadata, and platform errors for Squozi.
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

    /// Input buffer is empty (0 bytes).
    #[error("input image is empty (0 bytes)")]
    EmptyInput,

    /// Input buffer is truncated before a complete header or required data.
    #[error("input image is truncated or incomplete")]
    TruncatedInput,

    /// Input magic bytes do not match a supported image format.
    #[error("unsupported image format: {0}")]
    UnsupportedFormat(String),

    /// Failed to decode or normalize pixel data from the input stream.
    #[error("failed to decode image: {0}")]
    Decode(String),

    /// Failed to encode or optimize the output image.
    #[error("failed to encode image: {0}")]
    Encode(String),

    /// Malformed or invalid EXIF/TIFF/XMP/ICC metadata container.
    #[error("metadata processing error: {0}")]
    Metadata(String),

    /// Cooperative cancellation was triggered via `AtomicBool`.
    #[error("operation cancelled")]
    Cancelled,

    /// Filesystem I/O failure during batch read/write/rename.
    #[error("filesystem I/O error: {0}")]
    Io(String),

    /// Invalid or unsafe output path / subfolder / suffix configuration.
    #[error("invalid output path: {0}")]
    InvalidPath(String),
}

/// Alias for [`SquoziError`] used across the imaging and core pipeline APIs.
pub type CoreError = SquoziError;
