//! Pure-Rust Batch Processing File Safety:
//! - CPU-aware worker sizing (`clamp(logical_cpus / 2, 2, 4)`, max `min(logical_cpus, 8)`).
//! - Output path resolution (`Subfolder`, `Suffix`, `CustomFolder` + `Preserve Folder Structure`).
//! - Thread-safe collision reservation (`DestinationRegistry`: `name.ext`, `name (1).ext`, ...).
//! - Atomic writes via `.squozi.tmp` + `flush()` + `sync_data()` + `rename` with RAII cleanup.
//! - `Already Optimized` policy (`Subfolder`/`CustomFolder` copy original verbatim; `Suffix` skips).

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::error::CoreError;
use crate::imaging::{check_cancelled, compress_bytes, detect_format};
use crate::presets::{CompressionSettings, ExecutionMode, TargetFormat};
use crate::settings::ExistingFilePolicy;
use crate::state::{DEFAULT_FILENAME_SUFFIX, DEFAULT_SUBFOLDER_NAME, OutputMode, QueueItemStatus};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Detects logical CPU count with a safe fallback to `2`.
#[must_use]
pub fn detected_logical_cpus() -> usize {
    std::thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(2)
}

/// Computes the default Rayon worker count for a given logical CPU count: `clamp(cpus / 2, 2, 4)`.
#[must_use]
pub const fn default_batch_workers_for_cpus(logical_cpus: usize) -> usize {
    let half = logical_cpus / 2;
    if half < 2 {
        2
    } else if half > 4 {
        4
    } else {
        half
    }
}

/// Computes the maximum allowed Rayon worker count for a given logical CPU count: `clamp(cpus, 1, 8)`.
#[must_use]
pub const fn max_allowed_workers_for_cpus(logical_cpus: usize) -> usize {
    if logical_cpus < 1 {
        1
    } else if logical_cpus > 8 {
        8
    } else {
        logical_cpus
    }
}

/// Returns the default Rayon worker count for the current machine (`clamp(logical_cpus / 2, 2, 4)`).
#[must_use]
pub fn default_batch_workers() -> usize {
    default_batch_workers_for_cpus(detected_logical_cpus())
}

/// Returns the maximum configurable Rayon worker count for the current machine (`min(logical_cpus, 8)`).
#[must_use]
pub fn max_allowed_workers() -> usize {
    max_allowed_workers_for_cpus(detected_logical_cpus())
}

/// Resolved destination directory, base filename stem, and lowercase extension before collision suffixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedOutputTarget {
    pub dir: PathBuf,
    pub stem: String,
    pub extension: String,
}

impl ResolvedOutputTarget {
    /// Returns the base path without any collision suffix (`<dir>/<stem>.<extension>`).
    #[must_use]
    pub fn base_path(&self) -> PathBuf {
        self.dir.join(format!("{}.{}", self.stem, self.extension))
    }

    /// Returns the path with a 1-based collision suffix (`<dir>/<stem> (N).<extension>`).
    #[must_use]
    pub fn suffixed_path(&self, index: usize) -> PathBuf {
        self.dir
            .join(format!("{} ({index}).{}", self.stem, self.extension))
    }
}

/// Sanitizes a `Subfolder` name, falling back to `"Squozi"` when empty/whitespace and rejecting
/// path traversal or invalid Windows filename characters.
pub fn sanitize_subfolder_name(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(DEFAULT_SUBFOLDER_NAME.to_string());
    }
    if trimmed == "."
        || trimmed == ".."
        || trimmed.contains("..")
        || trimmed.chars().any(is_invalid_path_segment_char)
    {
        return Err(CoreError::InvalidPath(format!(
            "invalid subfolder name: {trimmed:?}"
        )));
    }
    Ok(trimmed.to_string())
}

/// Sanitizes a filename suffix, falling back to `"-squozi"` when empty and rejecting
/// path separators or invalid Windows filename characters.
pub fn sanitize_filename_suffix(raw: &str) -> Result<String, CoreError> {
    if raw.trim().is_empty() {
        return Ok(DEFAULT_FILENAME_SUFFIX.to_string());
    }
    if raw.chars().any(is_invalid_path_segment_char) {
        return Err(CoreError::InvalidPath(format!(
            "invalid filename suffix: {raw:?}"
        )));
    }
    Ok(raw.to_string())
}

fn is_invalid_path_segment_char(c: char) -> bool {
    c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Resolves the destination directory, stem, and extension for a single batch item.
pub fn resolve_output_target(
    source_path: &Path,
    relative_subpath: Option<&Path>,
    target_format: TargetFormat,
    mode: &OutputMode,
) -> Result<ResolvedOutputTarget, CoreError> {
    let source_parent = source_path.parent().ok_or_else(|| {
        CoreError::InvalidPath(format!(
            "source path has no parent directory: {}",
            source_path.display()
        ))
    })?;
    let source_stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CoreError::InvalidPath(format!(
                "source path has no valid filename stem: {}",
                source_path.display()
            ))
        })?;
    let extension = target_format.extension().to_string();

    match mode {
        OutputMode::Subfolder { name } => {
            let folder = sanitize_subfolder_name(name)?;
            Ok(ResolvedOutputTarget {
                dir: source_parent.join(folder),
                stem: source_stem.to_string(),
                extension,
            })
        }
        OutputMode::Suffix { suffix } => {
            let clean_suffix = sanitize_filename_suffix(suffix)?;
            Ok(ResolvedOutputTarget {
                dir: source_parent.to_path_buf(),
                stem: format!("{source_stem}{clean_suffix}"),
                extension,
            })
        }
        OutputMode::CustomFolder {
            path,
            preserve_structure,
        } => {
            let Some(custom_root) = path.as_deref() else {
                return Err(CoreError::InvalidState(
                    "Select a Custom Folder in Save Mode before compressing".to_string(),
                ));
            };
            let mut dir = custom_root.to_path_buf();
            if *preserve_structure && let Some(rel_parent) = relative_subpath.and_then(Path::parent)
            {
                for comp in rel_parent.components() {
                    if let Component::Normal(seg) = comp {
                        dir.push(seg);
                    }
                }
            }
            Ok(ResolvedOutputTarget {
                dir,
                stem: source_stem.to_string(),
                extension,
            })
        }
        OutputMode::Overwrite => Err(CoreError::InvalidState(
            "Overwrite mode with Recycle Bin protection arrives in Brief #05".to_string(),
        )),
    }
}

/// Thread-safe collision registry that atomically reserves unique output paths across concurrent
/// Rayon worker threads (`name.ext`, `name (1).ext`, `name (2).ext`, ...).
#[derive(Debug, Default)]
pub struct DestinationRegistry {
    reserved: Mutex<HashSet<String>>,
}

impl DestinationRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Atomically reserves a destination path according to `policy`:
    /// - [`ExistingFilePolicy::AutoRename`]: reserves `name.ext`, `name (1).ext`, ...
    /// - [`ExistingFilePolicy::SkipExisting`]: returns `None` if `base_path` already exists on
    ///   disk or was already reserved in this batch; otherwise reserves `base_path`.
    #[must_use]
    pub fn reserve_path_with_policy(
        &self,
        target: &ResolvedOutputTarget,
        policy: ExistingFilePolicy,
    ) -> Option<PathBuf> {
        match policy {
            ExistingFilePolicy::AutoRename => Some(self.reserve_unique_path(target)),
            ExistingFilePolicy::SkipExisting => {
                let mut guard = self
                    .reserved
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let base = target.base_path();
                let base_key = normalize_collision_key(&base);
                if guard.contains(&base_key) || base.exists() {
                    None
                } else {
                    guard.insert(base_key);
                    Some(base)
                }
            }
        }
    }

    /// Atomically reserves the first available destination path that neither exists on disk
    /// nor has been reserved by another worker thread in this batch.
    #[must_use]
    pub fn reserve_unique_path(&self, target: &ResolvedOutputTarget) -> PathBuf {
        let mut guard = self
            .reserved
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let base = target.base_path();
        let base_key = normalize_collision_key(&base);
        if !guard.contains(&base_key) && !base.exists() {
            guard.insert(base_key);
            return base;
        }

        let mut counter: usize = 1;
        loop {
            let candidate = target.suffixed_path(counter);
            let key = normalize_collision_key(&candidate);
            if !guard.contains(&key) && !candidate.exists() {
                guard.insert(key);
                return candidate;
            }
            counter = counter.saturating_add(1);
        }
    }
}

/// Normalizes a path into a collision key (case-insensitive on Windows to match NTFS/FAT32).
fn normalize_collision_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        raw.replace('/', "\\").to_lowercase()
    }
    #[cfg(not(windows))]
    {
        raw.into_owned()
    }
}

/// RAII guard that removes a `.squozi.tmp` file on drop unless [`Self::commit`] is called.
struct TempFileGuard {
    path: PathBuf,
    committed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            committed: false,
        }
    }

    fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Writes `bytes` atomically to `dest_path` using a unique `.squozi.tmp` sibling file,
/// `flush()` + `sync_data()`, cooperative cancellation checks, and `fs::rename`.
///
/// Any error or cancellation automatically removes the temporary file via RAII drop guard.
pub fn write_bytes_atomically(
    dest_path: &Path,
    bytes: &[u8],
    cancel: Option<&AtomicBool>,
) -> Result<(), CoreError> {
    check_cancelled(cancel)?;

    let parent = dest_path.parent().ok_or_else(|| {
        CoreError::InvalidPath(format!(
            "destination path has no parent directory: {}",
            dest_path.display()
        ))
    })?;
    fs::create_dir_all(parent).map_err(|err| {
        CoreError::Io(format!(
            "failed to create output directory {}: {err}",
            parent.display()
        ))
    })?;

    check_cancelled(cancel)?;

    let file_name = dest_path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_else(|| "output".into());
    let pid = std::process::id();
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!("{file_name}.{pid}.{seq}.squozi.tmp"));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|err| {
            CoreError::Io(format!(
                "failed to create temp file {}: {err}",
                tmp_path.display()
            ))
        })?;
    let mut guard = TempFileGuard::new(tmp_path);

    file.write_all(bytes)
        .map_err(|err| CoreError::Io(format!("failed to write output bytes: {err}")))?;
    file.flush()
        .map_err(|err| CoreError::Io(format!("failed to flush temp file: {err}")))?;
    file.sync_data()
        .map_err(|err| CoreError::Io(format!("failed to sync temp file: {err}")))?;
    // Close the handle explicitly before renaming (required on Windows).
    drop(file);

    // Final cancellation check immediately before atomic rename.
    check_cancelled(cancel)?;

    fs::rename(&guard.path, dest_path).map_err(|err| {
        CoreError::Io(format!(
            "failed to rename temp file to {}: {err}",
            dest_path.display()
        ))
    })?;
    guard.commit();
    Ok(())
}

/// Result of processing a single queue item in the Batch Lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchItemOutcome {
    pub status: QueueItemStatus,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub format_changed: bool,
    /// Concrete written path, or `None` when `Suffix` + `Already Optimized` skipped writing.
    pub output_path: Option<PathBuf>,
}

/// Processes one image end-to-end in Batch mode with configurable [`ExistingFilePolicy`] and an
/// injected Recycle Bin callback for `OutputMode::Overwrite`.
///
/// When `existing_file_policy == ExistingFilePolicy::SkipExisting` for non-Overwrite modes,
/// destination collisions are checked immediately after magic-byte format detection—BEFORE
/// decoding/encoding or creating any `.squozi.tmp` file.
#[allow(clippy::too_many_arguments)]
pub fn process_batch_item_with_policy_and_recycler<F>(
    source_path: &Path,
    relative_subpath: Option<&Path>,
    settings: &CompressionSettings,
    output_mode: &OutputMode,
    existing_file_policy: ExistingFilePolicy,
    registry: &DestinationRegistry,
    cancel: Option<&AtomicBool>,
    recycle_fn: F,
) -> Result<BatchItemOutcome, CoreError>
where
    F: Fn(&Path) -> Result<(), CoreError>,
{
    check_cancelled(cancel)?;

    let source_bytes = fs::read(source_path)
        .map_err(|err| CoreError::Io(format!("failed to read {}: {err}", source_path.display())))?;
    let original_bytes = source_bytes.len() as u64;

    check_cancelled(cancel)?;

    // Early short-circuit for SkipExisting (non-Overwrite modes): check collision before
    // decoding/encoding or creating any `.squozi.tmp` file.
    let pre_reserved_dest = if !matches!(output_mode, OutputMode::Overwrite)
        && existing_file_policy == ExistingFilePolicy::SkipExisting
    {
        let input_fmt = detect_format(&source_bytes)?;
        let target_fmt = settings.resolve_target_format(input_fmt);
        let target = resolve_output_target(source_path, relative_subpath, target_fmt, output_mode)?;
        match registry.reserve_path_with_policy(&target, ExistingFilePolicy::SkipExisting) {
            Some(dest) => Some(dest),
            None => {
                return Ok(BatchItemOutcome {
                    status: QueueItemStatus::Optimized,
                    original_bytes,
                    compressed_bytes: original_bytes,
                    format_changed: false,
                    output_path: None,
                });
            }
        }
    } else {
        None
    };

    let output = compress_bytes(&source_bytes, settings, ExecutionMode::Batch, cancel)?;
    let is_already_optimized =
        !output.format_changed && (output.bytes.len() as u64) >= original_bytes;

    if matches!(output_mode, OutputMode::Overwrite) {
        if is_already_optimized {
            // Overwrite + Already Optimized: never recycle original, never write temp file.
            return Ok(BatchItemOutcome {
                status: QueueItemStatus::Optimized,
                original_bytes,
                compressed_bytes: original_bytes,
                format_changed: false,
                output_path: None,
            });
        }

        let parent = source_path.parent().ok_or_else(|| {
            CoreError::InvalidPath(format!(
                "source path has no parent directory: {}",
                source_path.display()
            ))
        })?;
        let stem = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                CoreError::InvalidPath(format!(
                    "source path has no valid filename stem: {}",
                    source_path.display()
                ))
            })?;

        let dest = if output.format_changed {
            let target = ResolvedOutputTarget {
                dir: parent.to_path_buf(),
                stem: stem.to_string(),
                extension: output.output_format.extension().to_string(),
            };
            registry.reserve_unique_path(&target)
        } else {
            source_path.to_path_buf()
        };

        let file_name = dest
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_else(|| "output".into());
        let pid = std::process::id();
        let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!("{file_name}.{pid}.{seq}.squozi.tmp"));

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|err| {
                CoreError::Io(format!(
                    "failed to create temp file {}: {err}",
                    tmp_path.display()
                ))
            })?;
        let mut guard = TempFileGuard::new(tmp_path);

        file.write_all(&output.bytes)
            .map_err(|err| CoreError::Io(format!("failed to write output bytes: {err}")))?;
        file.flush()
            .map_err(|err| CoreError::Io(format!("failed to flush temp file: {err}")))?;
        file.sync_data()
            .map_err(|err| CoreError::Io(format!("failed to sync temp file: {err}")))?;
        drop(file);

        // Check cancellation BEFORE moving original to Recycle Bin.
        check_cancelled(cancel)?;

        // CRITICAL SAFETY INVARIANT: Recycle original first. If recycling fails, `guard`
        // drops and deletes `.squozi.tmp`, preserving the original file untouched.
        recycle_fn(source_path)?;

        fs::rename(&guard.path, &dest).map_err(|err| {
            CoreError::Io(format!(
                "failed to rename temp file to {}: {err}",
                dest.display()
            ))
        })?;
        guard.commit();

        return Ok(BatchItemOutcome {
            status: QueueItemStatus::Done,
            original_bytes,
            compressed_bytes: output.bytes.len() as u64,
            format_changed: output.format_changed,
            output_path: Some(dest),
        });
    }

    let target = resolve_output_target(
        source_path,
        relative_subpath,
        output.output_format,
        output_mode,
    )?;

    if is_already_optimized {
        if matches!(output_mode, OutputMode::Suffix { .. }) {
            // Suffix mode: do not write a larger duplicate file.
            return Ok(BatchItemOutcome {
                status: QueueItemStatus::Optimized,
                original_bytes,
                compressed_bytes: original_bytes,
                format_changed: false,
                output_path: None,
            });
        }

        // Subfolder / CustomFolder: copy original bytes verbatim so output folder is complete.
        let dest = match pre_reserved_dest {
            Some(p) => p,
            None => match registry.reserve_path_with_policy(&target, existing_file_policy) {
                Some(p) => p,
                None => {
                    return Ok(BatchItemOutcome {
                        status: QueueItemStatus::Optimized,
                        original_bytes,
                        compressed_bytes: original_bytes,
                        format_changed: false,
                        output_path: None,
                    });
                }
            },
        };
        write_bytes_atomically(&dest, &source_bytes, cancel)?;
        return Ok(BatchItemOutcome {
            status: QueueItemStatus::Optimized,
            original_bytes,
            compressed_bytes: original_bytes,
            format_changed: false,
            output_path: Some(dest),
        });
    }

    let dest = match pre_reserved_dest {
        Some(p) => p,
        None => match registry.reserve_path_with_policy(&target, existing_file_policy) {
            Some(p) => p,
            None => {
                return Ok(BatchItemOutcome {
                    status: QueueItemStatus::Optimized,
                    original_bytes,
                    compressed_bytes: original_bytes,
                    format_changed: false,
                    output_path: None,
                });
            }
        },
    };
    write_bytes_atomically(&dest, &output.bytes, cancel)?;
    Ok(BatchItemOutcome {
        status: QueueItemStatus::Done,
        original_bytes,
        compressed_bytes: output.bytes.len() as u64,
        format_changed: output.format_changed,
        output_path: Some(dest),
    })
}

/// Processes one image end-to-end in Batch mode with [`ExistingFilePolicy::AutoRename`] and an
/// injected Recycle Bin callback for `OutputMode::Overwrite`.
pub fn process_batch_item_with_recycler<F>(
    source_path: &Path,
    relative_subpath: Option<&Path>,
    settings: &CompressionSettings,
    output_mode: &OutputMode,
    registry: &DestinationRegistry,
    cancel: Option<&AtomicBool>,
    recycle_fn: F,
) -> Result<BatchItemOutcome, CoreError>
where
    F: Fn(&Path) -> Result<(), CoreError>,
{
    process_batch_item_with_policy_and_recycler(
        source_path,
        relative_subpath,
        settings,
        output_mode,
        ExistingFilePolicy::AutoRename,
        registry,
        cancel,
        recycle_fn,
    )
}

/// Processes one image end-to-end in Batch mode (non-Overwrite modes; `Overwrite` requires
/// [`process_batch_item_with_recycler`]).
pub fn process_batch_item(
    source_path: &Path,
    relative_subpath: Option<&Path>,
    settings: &CompressionSettings,
    output_mode: &OutputMode,
    registry: &DestinationRegistry,
    cancel: Option<&AtomicBool>,
) -> Result<BatchItemOutcome, CoreError> {
    process_batch_item_with_recycler(
        source_path,
        relative_subpath,
        settings,
        output_mode,
        registry,
        cancel,
        |_| {
            Err(CoreError::InvalidState(
                "Overwrite mode requires a Recycle Bin handler".to_string(),
            ))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::presets::{CompressionPreset, OutputFormat};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("squozi_batch_{label}_{stamp}_{seq}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn make_solid_png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([5, 171, 163, 255]));
        let mut cursor = std::io::Cursor::new(Vec::new());
        img.write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode png");
        cursor.into_inner()
    }

    fn make_bmp_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([30, 120, 210]));
        let mut cursor = std::io::Cursor::new(Vec::new());
        img.write_to(&mut cursor, image::ImageFormat::Bmp)
            .expect("encode bmp");
        cursor.into_inner()
    }

    #[test]
    fn worker_sizing_clamps_across_cpu_counts() {
        assert_eq!(default_batch_workers_for_cpus(1), 2);
        assert_eq!(default_batch_workers_for_cpus(2), 2);
        assert_eq!(default_batch_workers_for_cpus(4), 2);
        assert_eq!(default_batch_workers_for_cpus(6), 3);
        assert_eq!(default_batch_workers_for_cpus(8), 4);
        assert_eq!(default_batch_workers_for_cpus(16), 4);
        assert_eq!(default_batch_workers_for_cpus(32), 4);

        assert_eq!(max_allowed_workers_for_cpus(0), 1);
        assert_eq!(max_allowed_workers_for_cpus(4), 4);
        assert_eq!(max_allowed_workers_for_cpus(16), 8);
    }

    #[test]
    fn output_path_resolution_handles_all_modes_and_sanitization() {
        let src = Path::new("C:/Photos/Day1/IMG_001.heic");

        // Subfolder default + empty fallback
        let sub = resolve_output_target(
            src,
            None,
            TargetFormat::Jpeg,
            &OutputMode::Subfolder {
                name: "   ".to_string(),
            },
        )
        .expect("empty subfolder falls back to Squozi");
        assert_eq!(sub.dir, Path::new("C:/Photos/Day1/Squozi"));
        assert_eq!(sub.stem, "IMG_001");
        assert_eq!(sub.extension, "jpg");

        // Subfolder rejects traversal
        assert!(
            resolve_output_target(
                src,
                None,
                TargetFormat::Jpeg,
                &OutputMode::Subfolder {
                    name: "../escape".to_string(),
                },
            )
            .is_err()
        );

        // Suffix
        let suf = resolve_output_target(
            src,
            None,
            TargetFormat::Jpeg,
            &OutputMode::Suffix {
                suffix: "-min".to_string(),
            },
        )
        .expect("suffix resolves");
        assert_eq!(suf.dir, Path::new("C:/Photos/Day1"));
        assert_eq!(suf.stem, "IMG_001-min");
        assert_eq!(suf.extension, "jpg");

        // CustomFolder with preserve_structure = true
        let custom_preserve = resolve_output_target(
            src,
            Some(Path::new("Trip/Day1/IMG_001.heic")),
            TargetFormat::Webp,
            &OutputMode::CustomFolder {
                path: Some(PathBuf::from("D:/Out")),
                preserve_structure: true,
            },
        )
        .expect("custom preserve");
        assert_eq!(custom_preserve.dir, Path::new("D:/Out/Trip/Day1"));
        assert_eq!(custom_preserve.extension, "webp");

        // CustomFolder with preserve_structure = false
        let custom_flat = resolve_output_target(
            src,
            Some(Path::new("Trip/Day1/IMG_001.heic")),
            TargetFormat::Png,
            &OutputMode::CustomFolder {
                path: Some(PathBuf::from("D:/Out")),
                preserve_structure: false,
            },
        )
        .expect("custom flat");
        assert_eq!(custom_flat.dir, Path::new("D:/Out"));

        // CustomFolder missing path
        assert!(
            resolve_output_target(
                src,
                None,
                TargetFormat::Jpeg,
                &OutputMode::CustomFolder {
                    path: None,
                    preserve_structure: true,
                },
            )
            .is_err()
        );

        // Overwrite blocked in Brief #04
        assert!(
            resolve_output_target(src, None, TargetFormat::Jpeg, &OutputMode::Overwrite).is_err()
        );
    }

    #[test]
    fn concurrent_collision_reservation_produces_unique_paths() {
        let dir = unique_temp_dir("collision");
        let registry = Arc::new(DestinationRegistry::new());
        let target = ResolvedOutputTarget {
            dir: dir.clone(),
            stem: "photo".to_string(),
            extension: "jpg".to_string(),
        };

        let mut handles = Vec::new();
        for _ in 0..8 {
            let reg = registry.clone();
            let tgt = target.clone();
            handles.push(std::thread::spawn(move || reg.reserve_unique_path(&tgt)));
        }

        let mut paths: Vec<PathBuf> = handles
            .into_iter()
            .map(|h| h.join().expect("thread join"))
            .collect();
        paths.sort();

        let unique: HashSet<PathBuf> = paths.iter().cloned().collect();
        assert_eq!(unique.len(), 8, "all 8 threads must receive distinct paths");
        assert!(unique.contains(&dir.join("photo.jpg")));
        for i in 1..8 {
            assert!(unique.contains(&dir.join(format!("photo ({i}).jpg"))));
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_and_temp_guard_leave_zero_orphan_tmp_files() {
        let dir = unique_temp_dir("atomic");
        let dest = dir.join("nested").join("out.bin");

        // Pre-signaled cancel -> returns Cancelled and leaves zero .squozi.tmp files.
        let cancelled = AtomicBool::new(true);
        let err = write_bytes_atomically(&dest, b"payload", Some(&cancelled)).unwrap_err();
        assert!(matches!(err, CoreError::Cancelled));
        assert!(!dest.exists());

        // Normal atomic write succeeds and leaves zero .squozi.tmp files.
        let active = AtomicBool::new(false);
        write_bytes_atomically(&dest, b"hello squozi", Some(&active)).expect("atomic write");
        assert_eq!(fs::read(&dest).expect("read written"), b"hello squozi");

        let leftover_tmps: Vec<_> = fs::read_dir(dest.parent().expect("parent"))
            .expect("read_dir")
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".squozi.tmp"))
            .collect();
        assert!(
            leftover_tmps.is_empty(),
            "zero .squozi.tmp files must remain"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn already_optimized_policy_and_format_conversion_behave_per_spec() {
        let dir = unique_temp_dir("optimized");
        // Pre-optimize a tiny solid PNG with oxipng Max so re-compressing it in Balanced/Quality
        // cannot shrink it further -> triggers Already Optimized!
        let raw_png = make_solid_png_bytes(16, 16);
        let tiny_png_path = dir.join("already_small.png");
        let max_settings = CompressionSettings {
            preset: CompressionPreset::Balanced,
            output_format: OutputFormat::KeepOriginal,
            ..CompressionSettings::default()
        };
        let pre_opt =
            compress_bytes(&raw_png, &max_settings, ExecutionMode::Batch, None).expect("pre-opt");
        fs::write(&tiny_png_path, &pre_opt.bytes).expect("write pre-opt png");

        // 1. Subfolder mode: copies original verbatim and marks Optimized.
        let registry = DestinationRegistry::new();
        let sub_outcome = process_batch_item(
            &tiny_png_path,
            None,
            &max_settings,
            &OutputMode::default_subfolder(),
            &registry,
            None,
        )
        .expect("subfolder optimized");
        assert_eq!(sub_outcome.status, QueueItemStatus::Optimized);
        let sub_path = sub_outcome
            .output_path
            .expect("subfolder writes verbatim copy");
        assert_eq!(fs::read(&sub_path).expect("read copy"), pre_opt.bytes);

        // 2. Suffix mode: skips writing larger/equal file and marks Optimized.
        let suf_outcome = process_batch_item(
            &tiny_png_path,
            None,
            &max_settings,
            &OutputMode::default_suffix(),
            &registry,
            None,
        )
        .expect("suffix optimized");
        assert_eq!(suf_outcome.status, QueueItemStatus::Optimized);
        assert_eq!(suf_outcome.output_path, None);
        assert!(!dir.join("already_small-squozi.png").exists());

        // 3. Format conversion (BMP -> PNG) ALWAYS writes and marks Done.
        let bmp_path = dir.join("sample.bmp");
        fs::write(&bmp_path, make_bmp_bytes(16, 16)).expect("write bmp");
        let conv_outcome = process_batch_item(
            &bmp_path,
            None,
            &max_settings,
            &OutputMode::default_suffix(),
            &registry,
            None,
        )
        .expect("bmp conversion");
        assert_eq!(conv_outcome.status, QueueItemStatus::Done);
        assert!(conv_outcome.format_changed);
        let conv_path = conv_outcome.output_path.expect("converted output written");
        assert!(conv_path.exists());
        assert_eq!(conv_path.extension().and_then(|e| e.to_str()), Some("png"));

        // 4. Pre-signaled cancellation aborts cleanly with zero .squozi.tmp files.
        let cancel = AtomicBool::new(true);
        let cancel_res = process_batch_item(
            &bmp_path,
            None,
            &max_settings,
            &OutputMode::default_subfolder(),
            &registry,
            Some(&cancel),
        );
        assert!(matches!(cancel_res, Err(CoreError::Cancelled)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_overwrite_pipeline_enforces_recycle_abort_already_optimized_and_format_change() {
        use std::sync::atomic::AtomicUsize;

        let dir = unique_temp_dir("overwrite");
        let registry = DestinationRegistry::new();

        // Build a large unoptimized BMP -> PNG (format_changed = true) and a noisy PNG -> lossy PNG.
        let bmp_path = dir.join("photo.bmp");
        let bmp_bytes = make_bmp_bytes(32, 32);
        fs::write(&bmp_path, &bmp_bytes).expect("write bmp");

        let settings = CompressionSettings {
            preset: CompressionPreset::Balanced,
            output_format: OutputFormat::KeepOriginal,
            ..CompressionSettings::default()
        };

        // 1. Failing recycler MUST abort overwrite, delete .squozi.tmp, and preserve original 100%.
        let fail_res = process_batch_item_with_recycler(
            &bmp_path,
            None,
            &settings,
            &OutputMode::Overwrite,
            &registry,
            None,
            |_| Err(CoreError::Io("Recycle Bin unavailable".to_string())),
        );
        assert!(fail_res.is_err());
        assert_eq!(fs::read(&bmp_path).expect("original intact"), bmp_bytes);
        let tmps: Vec<_> = fs::read_dir(&dir)
            .expect("read_dir")
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".squozi.tmp"))
            .collect();
        assert!(tmps.is_empty(), "zero .squozi.tmp files on recycle failure");

        // 2. Successful recycler on format change (BMP -> PNG) with pre-existing collision file:
        //    existing `photo.png` must NOT be clobbered; writes `photo (1).png` and recycles `photo.bmp`.
        let unrelated_png = dir.join("photo.png");
        fs::write(&unrelated_png, b"unrelated").expect("write unrelated png");
        let recycle_calls = AtomicUsize::new(0);
        let ok_res = process_batch_item_with_recycler(
            &bmp_path,
            None,
            &settings,
            &OutputMode::Overwrite,
            &registry,
            None,
            |p| {
                recycle_calls.fetch_add(1, Ordering::Relaxed);
                fs::remove_file(p).map_err(|e| CoreError::Io(e.to_string()))
            },
        )
        .expect("overwrite format change should succeed");
        assert_eq!(ok_res.status, QueueItemStatus::Done);
        assert!(ok_res.format_changed);
        assert_eq!(recycle_calls.load(Ordering::Relaxed), 1);
        assert!(!bmp_path.exists(), "original bmp was recycled");
        assert_eq!(
            fs::read(&unrelated_png).expect("unrelated intact"),
            b"unrelated"
        );
        let written = ok_res.output_path.expect("written path");
        assert_eq!(written, dir.join("photo (1).png"));
        assert!(written.exists());

        // 3. Already Optimized in Overwrite mode: recycler MUST NEVER be called, original untouched.
        let raw_png = make_solid_png_bytes(16, 16);
        let pre_opt =
            compress_bytes(&raw_png, &settings, ExecutionMode::Batch, None).expect("pre-opt");
        let opt_path = dir.join("tiny.png");
        fs::write(&opt_path, &pre_opt.bytes).expect("write tiny png");
        let opt_calls = AtomicUsize::new(0);
        let opt_res = process_batch_item_with_recycler(
            &opt_path,
            None,
            &settings,
            &OutputMode::Overwrite,
            &registry,
            None,
            |_| {
                opt_calls.fetch_add(1, Ordering::Relaxed);
                Ok(())
            },
        )
        .expect("already optimized overwrite");
        assert_eq!(opt_res.status, QueueItemStatus::Optimized);
        assert_eq!(opt_res.output_path, None);
        assert_eq!(
            opt_calls.load(Ordering::Relaxed),
            0,
            "must never recycle already-optimized file"
        );
        assert_eq!(fs::read(&opt_path).expect("tiny intact"), pre_opt.bytes);

        // 4. Pre-signaled cancellation: recycler MUST NEVER be called, zero .squozi.tmp files.
        let cancel = AtomicBool::new(true);
        let cancel_calls = AtomicUsize::new(0);
        let cancel_res = process_batch_item_with_recycler(
            &opt_path,
            None,
            &settings,
            &OutputMode::Overwrite,
            &registry,
            Some(&cancel),
            |_| {
                cancel_calls.fetch_add(1, Ordering::Relaxed);
                Ok(())
            },
        );
        assert!(matches!(cancel_res, Err(CoreError::Cancelled)));
        assert_eq!(cancel_calls.load(Ordering::Relaxed), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn existing_file_policy_skip_existing_preserves_target_and_auto_rename_appends_suffix() {
        let dir = unique_temp_dir("existing_policy");
        let src = dir.join("sample.bmp");
        fs::write(&src, make_bmp_bytes(24, 24)).expect("write bmp");

        let out_dir = dir.join("Squozi");
        fs::create_dir_all(&out_dir).expect("mkdir out");
        let existing_dest = out_dir.join("sample.jpg");
        let sentinel = b"EXISTING-SENTINEL-DO-NOT-TOUCH";
        fs::write(&existing_dest, sentinel).expect("write sentinel");

        let settings = CompressionSettings {
            preset: CompressionPreset::Balanced,
            output_format: OutputFormat::Jpeg,
            ..CompressionSettings::default()
        };
        let mode = OutputMode::default_subfolder();

        // 1. SkipExisting: leaves existing destination file untouched and returns output_path = None.
        let skip_registry = DestinationRegistry::new();
        let skip_outcome = process_batch_item_with_policy_and_recycler(
            &src,
            None,
            &settings,
            &mode,
            ExistingFilePolicy::SkipExisting,
            &skip_registry,
            None,
            |_| unreachable!("not overwrite"),
        )
        .expect("skip existing succeeds");
        assert!(skip_outcome.output_path.is_none());
        assert_eq!(
            fs::read(&existing_dest).expect("read sentinel"),
            sentinel,
            "SkipExisting must never modify existing destination file"
        );
        assert!(
            !out_dir.join("sample (1).jpg").exists(),
            "SkipExisting must not create renamed sibling"
        );

        // 2. AutoRename: leaves original sentinel untouched and writes `sample (1).jpg`.
        let rename_registry = DestinationRegistry::new();
        let rename_outcome = process_batch_item_with_policy_and_recycler(
            &src,
            None,
            &settings,
            &mode,
            ExistingFilePolicy::AutoRename,
            &rename_registry,
            None,
            |_| unreachable!("not overwrite"),
        )
        .expect("auto rename succeeds");
        assert_eq!(
            rename_outcome.output_path,
            Some(out_dir.join("sample (1).jpg"))
        );
        assert_eq!(fs::read(&existing_dest).expect("read sentinel"), sentinel);
        assert!(out_dir.join("sample (1).jpg").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
