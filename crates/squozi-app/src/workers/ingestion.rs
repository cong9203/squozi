//! Dedicated Ingestion & Thumbnail Lane (`std::thread` + `crossbeam-channel` + `walkdir`).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;

use crossbeam_channel::{Receiver, Sender, unbounded};
use gpui::RenderImage;
use squozi_core::{CoreError, InputFormat, decode_image, detect_format};
use walkdir::WalkDir;

use crate::images::decoded_to_thumbnail_render_image;

/// Supported input file extensions (checked case-insensitively before magic-byte sniffing).
pub const SUPPORTED_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "heic", "heif"];

/// Number of discovered items buffered before streaming a batch to the UI thread.
const STREAM_BATCH_SIZE: usize = 16;

/// Metadata for a single validated image discovered during ingestion.
#[derive(Debug, Clone)]
pub struct IngestedItem {
    pub id: u64,
    pub path: PathBuf,
    pub canonical_path: PathBuf,
    pub filename: String,
    /// Path relative to the dropped/picked root folder (`None` for individually picked/dropped files).
    pub relative_subpath: Option<PathBuf>,
    pub input_format: InputFormat,
    pub original_bytes: u64,
}

/// Pure scan summary returned by [`scan_paths`].
#[derive(Debug, Default)]
pub struct ScanResult {
    pub items: Vec<IngestedItem>,
    pub skipped_duplicates: usize,
    pub skipped_unsupported: usize,
}

/// Commands sent from the UI thread to the Ingestion & Thumbnail worker.
pub enum IngestionCommand {
    IngestPaths {
        generation: u64,
        paths: Vec<PathBuf>,
        existing_canonical: HashSet<PathBuf>,
    },
    Shutdown,
}

/// Events streamed from the Ingestion & Thumbnail worker back to the UI thread.
pub enum IngestionEvent {
    ItemsBatch {
        generation: u64,
        items: Vec<IngestedItem>,
    },
    /// Emitted immediately once `walkdir` discovery + validation completes (before thumbnails finish).
    ScanComplete {
        generation: u64,
        added_count: usize,
        skipped_duplicates: usize,
        skipped_unsupported: usize,
    },
    ThumbnailReady {
        generation: u64,
        item_id: u64,
        thumbnail: Arc<RenderImage>,
    },
    ItemError {
        generation: u64,
        item_id: u64,
        error: String,
    },
}

/// Handle to the dedicated Ingestion & Thumbnail background thread.
pub struct IngestionWorker {
    cmd_tx: Sender<IngestionCommand>,
    active_generation: Arc<AtomicU64>,
}

impl IngestionWorker {
    /// Spawns the dedicated `squozi-ingestion` worker thread and returns `(worker, event_rx)`.
    #[must_use]
    pub fn spawn() -> (Self, Receiver<IngestionEvent>) {
        let (cmd_tx, cmd_rx) = unbounded::<IngestionCommand>();
        let (evt_tx, evt_rx) = unbounded::<IngestionEvent>();
        let active_generation = Arc::new(AtomicU64::new(1));
        let next_item_id = Arc::new(AtomicU64::new(1));

        let gen_ref = active_generation.clone();

        let _ = thread::Builder::new()
            .name("squozi-ingestion".to_string())
            .spawn(move || {
                ingestion_thread_loop(cmd_rx, evt_tx, gen_ref, next_item_id);
            });

        (
            Self {
                cmd_tx,
                active_generation,
            },
            evt_rx,
        )
    }

    /// Returns the current active generation ID.
    #[must_use]
    pub fn current_generation(&self) -> u64 {
        self.active_generation.load(Ordering::Relaxed)
    }

    /// Cancels all in-flight ingestion/thumbnail work by advancing the generation ID.
    pub fn cancel_all(&self) -> u64 {
        self.active_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Enqueues dropped or picked files/folders for background scanning and thumbnail decoding.
    pub fn ingest(&self, paths: Vec<PathBuf>, existing_canonical: HashSet<PathBuf>) {
        let generation = self.active_generation.load(Ordering::Relaxed);
        let _ = self.cmd_tx.send(IngestionCommand::IngestPaths {
            generation,
            paths,
            existing_canonical,
        });
    }

    /// Signals the worker thread to exit cleanly.
    pub fn shutdown(&self) {
        self.cancel_all();
        let _ = self.cmd_tx.send(IngestionCommand::Shutdown);
    }
}

/// Returns `true` if `path` has a supported image extension (case-insensitive).
#[must_use]
pub fn has_supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

/// Sniffs magic bytes (first 64 bytes) and file size for a candidate file path.
fn inspect_candidate_file(path: &Path) -> Option<(InputFormat, u64)> {
    if !has_supported_extension(path) {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let mut header = [0u8; 64];
    let n = file.read(&mut header).ok()?;
    let format = detect_format(&header[..n]).ok()?;
    Some((format, meta.len()))
}

/// Recursively scans `paths`, deduplicates via `std::fs::canonicalize`, validates magic bytes,
/// and records deterministic `relative_subpath` via `file_path.strip_prefix(root_dir)` for
/// folders (`None` for individually dropped/picked files).
///
/// Calls `on_batch` as each chunk of `STREAM_BATCH_SIZE` items is discovered so the UI can
/// populate the Queue and trigger the first Live Preview immediately without waiting for the
/// entire folder scan to finish.
pub fn scan_paths_streaming(
    paths: &[PathBuf],
    existing_canonical: &mut HashSet<PathBuf>,
    next_id: &AtomicU64,
    is_cancelled: &impl Fn() -> bool,
    mut on_batch: impl FnMut(&[IngestedItem]),
) -> ScanResult {
    let mut result = ScanResult::default();
    let mut pending_batch = Vec::with_capacity(STREAM_BATCH_SIZE);

    let mut flush_if_full = |batch: &mut Vec<IngestedItem>| {
        if batch.len() >= STREAM_BATCH_SIZE {
            on_batch(batch);
            batch.clear();
        }
    };

    for root in paths {
        if is_cancelled() {
            break;
        }
        if root.is_dir() {
            for entry in WalkDir::new(root).follow_links(false).into_iter().flatten() {
                if is_cancelled() {
                    break;
                }
                if !entry.file_type().is_file() {
                    continue;
                }
                let file_path = entry.into_path();
                let relative_subpath = file_path.strip_prefix(root).ok().map(Path::to_path_buf);
                if let Some(item) = try_accept_file(
                    file_path,
                    relative_subpath,
                    existing_canonical,
                    next_id,
                    &mut result,
                ) {
                    pending_batch.push(item);
                    flush_if_full(&mut pending_batch);
                }
            }
        } else if root.is_file() {
            if let Some(item) =
                try_accept_file(root.clone(), None, existing_canonical, next_id, &mut result)
            {
                pending_batch.push(item);
                flush_if_full(&mut pending_batch);
            }
        } else {
            result.skipped_unsupported += 1;
        }
    }

    if !pending_batch.is_empty() && !is_cancelled() {
        on_batch(&pending_batch);
    }

    result
}

/// Non-streaming convenience wrapper around [`scan_paths_streaming`] used by unit tests.
#[cfg(test)]
pub fn scan_paths(
    paths: &[PathBuf],
    existing_canonical: &mut HashSet<PathBuf>,
    next_id: &AtomicU64,
    is_cancelled: &impl Fn() -> bool,
) -> ScanResult {
    scan_paths_streaming(paths, existing_canonical, next_id, is_cancelled, |_| {})
}

fn try_accept_file(
    file_path: PathBuf,
    relative_subpath: Option<PathBuf>,
    existing_canonical: &mut HashSet<PathBuf>,
    next_id: &AtomicU64,
    result: &mut ScanResult,
) -> Option<IngestedItem> {
    let Some((input_format, original_bytes)) = inspect_candidate_file(&file_path) else {
        result.skipped_unsupported += 1;
        return None;
    };

    let canonical_path = fs::canonicalize(&file_path).unwrap_or_else(|_| file_path.clone());
    if !existing_canonical.insert(canonical_path.clone()) {
        result.skipped_duplicates += 1;
        return None;
    }

    let filename = file_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_path.display().to_string());

    let id = next_id.fetch_add(1, Ordering::Relaxed);
    let item = IngestedItem {
        id,
        path: file_path,
        canonical_path,
        filename,
        relative_subpath,
        input_format,
        original_bytes,
    };
    result.items.push(item.clone());
    Some(item)
}

fn ingestion_thread_loop(
    cmd_rx: Receiver<IngestionCommand>,
    evt_tx: Sender<IngestionEvent>,
    active_generation: Arc<AtomicU64>,
    next_item_id: Arc<AtomicU64>,
) {
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            IngestionCommand::Shutdown => break,
            IngestionCommand::IngestPaths {
                generation,
                paths,
                mut existing_canonical,
            } => {
                let is_cancelled = || active_generation.load(Ordering::Relaxed) != generation;
                if is_cancelled() {
                    continue;
                }

                let scan = scan_paths_streaming(
                    &paths,
                    &mut existing_canonical,
                    &next_item_id,
                    &is_cancelled,
                    |chunk| {
                        let _ = evt_tx.send(IngestionEvent::ItemsBatch {
                            generation,
                            items: chunk.to_vec(),
                        });
                    },
                );
                if is_cancelled() {
                    continue;
                }

                // Clear "Scanning X path(s)..." immediately once discovery finishes, before
                // background thumbnail decoding runs.
                let _ = evt_tx.send(IngestionEvent::ScanComplete {
                    generation,
                    added_count: scan.items.len(),
                    skipped_duplicates: scan.skipped_duplicates,
                    skipped_unsupported: scan.skipped_unsupported,
                });

                // Decode EXIF-oriented <= 96px BGRA thumbnails in the background using Bilinear.
                for item in &scan.items {
                    if is_cancelled() {
                        break;
                    }
                    let cancel_flag = AtomicBool::new(false);
                    match decode_thumbnail(&item.path, &cancel_flag) {
                        Ok(thumb) => {
                            if is_cancelled() {
                                break;
                            }
                            let _ = evt_tx.send(IngestionEvent::ThumbnailReady {
                                generation,
                                item_id: item.id,
                                thumbnail: thumb,
                            });
                        }
                        Err(CoreError::Cancelled) => break,
                        Err(err) => {
                            if is_cancelled() {
                                break;
                            }
                            let _ = evt_tx.send(IngestionEvent::ItemError {
                                generation,
                                item_id: item.id,
                                error: err.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
}

fn decode_thumbnail(path: &Path, cancel: &AtomicBool) -> Result<Arc<RenderImage>, CoreError> {
    let bytes = fs::read(path).map_err(|err| CoreError::Decode(err.to_string()))?;
    let decoded = decode_image(&bytes, Some(cancel))?;
    let (_w, _h, render_img) = decoded_to_thumbnail_render_image(&decoded)?;
    Ok(render_img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_minimal_png_bytes() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([5, 171, 163, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png)
            .expect("encode test png");
        buf.into_inner()
    }

    #[test]
    fn scan_paths_deduplicates_filters_magic_bytes_and_preserves_relative_subpath() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("squozi_ingest_test_{stamp}"));
        let nested = root.join("vacation").join("day1");
        fs::create_dir_all(&nested).expect("create temp dirs");

        let valid_png = nested.join("photo.PNG");
        let fake_jpg = nested.join("fake.jpg");
        let txt_file = root.join("readme.txt");
        let standalone = std::env::temp_dir().join(format!("squozi_standalone_{stamp}.png"));

        let png_bytes = make_minimal_png_bytes();
        fs::write(&valid_png, &png_bytes).expect("write valid png");
        fs::write(&fake_jpg, b"not a real jpeg").expect("write fake jpg");
        fs::write(&txt_file, b"hello").expect("write txt");
        fs::write(&standalone, &png_bytes).expect("write standalone png");

        let mut existing = HashSet::new();
        let next_id = AtomicU64::new(1);

        // First scan: folder + standalone file + duplicate of valid_png.
        let res = scan_paths(
            &[root.clone(), standalone.clone(), valid_png.clone()],
            &mut existing,
            &next_id,
            &|| false,
        );

        assert_eq!(
            res.items.len(),
            2,
            "only valid_png and standalone should be accepted"
        );
        assert_eq!(
            res.skipped_duplicates, 1,
            "duplicate valid_png should be skipped"
        );
        assert_eq!(
            res.skipped_unsupported, 2,
            "fake.jpg and readme.txt should be skipped"
        );

        let folder_item = res
            .items
            .iter()
            .find(|i| i.filename == "photo.PNG")
            .expect("folder item present");
        assert_eq!(
            folder_item.relative_subpath.as_deref(),
            Some(
                Path::new("vacation")
                    .join("day1")
                    .join("photo.PNG")
                    .as_path()
            ),
            "relative_subpath must be computed via strip_prefix(root_dir)"
        );
        assert_eq!(folder_item.input_format, InputFormat::Png);

        let standalone_item = res
            .items
            .iter()
            .find(|i| i.path == standalone)
            .expect("standalone item present");
        assert_eq!(
            standalone_item.relative_subpath, None,
            "individually dropped/picked files must have relative_subpath == None"
        );

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_file(&standalone);
    }
}
