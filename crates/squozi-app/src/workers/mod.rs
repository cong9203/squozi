//! Dedicated background concurrency lanes (`std::thread` + `crossbeam-channel`, zero `tokio`).
//!
//! - [`ingestion`]: Recursive `walkdir` scanning, magic-byte validation, canonical deduplication,
//!   deterministic `relative_subpath` capture, and `<= 96px` BGRA thumbnail generation.
//! - [`preview`]: Single cancel-and-replace Live Preview worker with a `<= 3`-entry `Arc` LRU
//!   decoded cache, full-resolution `ExecutionMode::LivePreview` compression, and `<= 2560px`
//!   BGRA display textures.

pub mod batch;
pub mod ingestion;
pub mod preview;
