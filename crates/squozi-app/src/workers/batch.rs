//! Dedicated Batch Processing Lane (`rayon::ThreadPool` + `crossbeam-channel`, zero `tokio`).
//!
//! Uses an isolated, bounded `rayon::ThreadPool` (`default_batch_workers()` or user-configured
//! `worker_threads` clamped to `1..=max_allowed_workers()`) with a shared `Arc<AtomicBool>`
//! cooperative cancellation token and thread-safe `DestinationRegistry`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crossbeam_channel::{Receiver, unbounded};
use rayon::prelude::*;
use squozi_core::{
    CompressionSettings, CoreError, CtaKind, DestinationRegistry, ExistingFilePolicy, OutputMode,
    QueueItemStatus, max_allowed_workers, process_batch_item_with_policy_and_recycler,
};

use crate::platform::windows::recycle_file_to_bin;

/// Single item scheduled for batch execution.
#[derive(Debug, Clone)]
pub struct BatchJobItem {
    pub id: u64,
    pub path: PathBuf,
    pub relative_subpath: Option<PathBuf>,
}

/// Configuration for one batch execution run.
pub struct BatchRunConfig {
    pub worker_threads: usize,
    pub settings: CompressionSettings,
    pub output_mode: OutputMode,
    pub existing_file_policy: ExistingFilePolicy,
    pub items: Vec<BatchJobItem>,
    pub cancel: Arc<AtomicBool>,
}

/// Progress and completion events streamed from the Batch Lane back to the UI thread.
pub enum BatchEvent {
    ItemStarted {
        item_id: u64,
    },
    ItemFinished {
        item_id: u64,
        status: QueueItemStatus,
        original_bytes: u64,
        compressed_bytes: u64,
        format_changed: bool,
        output_path: Option<PathBuf>,
    },
    ItemCancelled {
        item_id: u64,
    },
    ItemFailed {
        item_id: u64,
        error: String,
    },
    BatchComplete {
        total: usize,
        succeeded: usize,
        optimized: usize,
        written_count: usize,
        cancelled: usize,
        failed: usize,
        total_original_bytes: u64,
        total_output_bytes: u64,
        last_output_dir: Option<PathBuf>,
    },
}

/// Pure item-selection helper for the CTA Lifecycle State Machine:
/// - `Compress`: all `Pending` items.
/// - `CompressNew`: only `Pending` and `Cancelled` items (explicitly skips `Error`, `Done`, `Optimized`).
/// - `RecompressAll`: all items in the queue (including `Error`).
/// - `Disabled` / `Cancel`: empty.
#[must_use]
pub fn select_batch_item_ids(items: &[(u64, QueueItemStatus)], cta_kind: CtaKind) -> Vec<u64> {
    match cta_kind {
        CtaKind::Compress => items
            .iter()
            .filter(|(_, status)| matches!(status, QueueItemStatus::Pending))
            .map(|(id, _)| *id)
            .collect(),
        CtaKind::CompressNew => items
            .iter()
            .filter(|(_, status)| {
                matches!(
                    status,
                    QueueItemStatus::Pending | QueueItemStatus::Cancelled
                )
            })
            .map(|(id, _)| *id)
            .collect(),
        CtaKind::RecompressAll => items.iter().map(|(id, _)| *id).collect(),
        CtaKind::Disabled | CtaKind::Cancel => Vec::new(),
    }
}

/// Strips Windows verbatim path prefixes (`\\?\` and `\\?\UNC\`) before passing a directory path
/// to `explorer.exe`, which otherwise fails and falls back to the Documents folder.
#[must_use]
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Spawns a dedicated batch coordinator thread backed by a bounded `rayon::ThreadPool` and
/// returns a `crossbeam_channel::Receiver<BatchEvent>` (to be drained strictly on
/// `cx.background_executor()`, never on the GPUI foreground thread).
#[must_use]
pub fn spawn_batch_run(config: BatchRunConfig) -> Receiver<BatchEvent> {
    let (evt_tx, evt_rx) = unbounded::<BatchEvent>();

    let _ = thread::Builder::new()
        .name("squozi-batch-coord".to_string())
        .spawn(move || {
            let total = config.items.len();
            let threads = config.worker_threads.clamp(1, max_allowed_workers());

            let pool = match rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .thread_name(|idx| format!("squozi-batch-{idx}"))
                .build()
            {
                Ok(p) => p,
                Err(err) => {
                    for item in &config.items {
                        let _ = evt_tx.send(BatchEvent::ItemFailed {
                            item_id: item.id,
                            error: format!("failed to initialize batch pool: {err}"),
                        });
                    }
                    let _ = evt_tx.send(BatchEvent::BatchComplete {
                        total,
                        succeeded: 0,
                        optimized: 0,
                        written_count: 0,
                        cancelled: 0,
                        failed: total,
                        total_original_bytes: 0,
                        total_output_bytes: 0,
                        last_output_dir: None,
                    });
                    return;
                }
            };

            let registry = DestinationRegistry::new();
            let succeeded = AtomicUsize::new(0);
            let optimized = AtomicUsize::new(0);
            let written_count = AtomicUsize::new(0);
            let cancelled = AtomicUsize::new(0);
            let failed = AtomicUsize::new(0);
            let total_original_bytes = AtomicU64::new(0);
            let total_output_bytes = AtomicU64::new(0);
            let last_output_dir: Mutex<Option<PathBuf>> = Mutex::new(None);

            pool.install(|| {
                config.items.par_iter().for_each(|item| {
                    if config.cancel.load(Ordering::Relaxed) {
                        cancelled.fetch_add(1, Ordering::Relaxed);
                        let _ = evt_tx.send(BatchEvent::ItemCancelled { item_id: item.id });
                        return;
                    }

                    let _ = evt_tx.send(BatchEvent::ItemStarted { item_id: item.id });

                    match process_batch_item_with_policy_and_recycler(
                        &item.path,
                        item.relative_subpath.as_deref(),
                        &config.settings,
                        &config.output_mode,
                        config.existing_file_policy,
                        &registry,
                        Some(&config.cancel),
                        recycle_file_to_bin,
                    ) {
                        Ok(outcome) => {
                            if let Some(ref out_path) = outcome.output_path {
                                written_count.fetch_add(1, Ordering::Relaxed);
                                if let Some(parent) = out_path.parent() {
                                    let mut guard =
                                        last_output_dir.lock().unwrap_or_else(|p| p.into_inner());
                                    *guard = Some(parent.to_path_buf());
                                }
                            }
                            total_original_bytes
                                .fetch_add(outcome.original_bytes, Ordering::Relaxed);
                            total_output_bytes
                                .fetch_add(outcome.compressed_bytes, Ordering::Relaxed);
                            match outcome.status {
                                QueueItemStatus::Optimized => {
                                    optimized.fetch_add(1, Ordering::Relaxed);
                                }
                                _ => {
                                    succeeded.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            let _ = evt_tx.send(BatchEvent::ItemFinished {
                                item_id: item.id,
                                status: outcome.status,
                                original_bytes: outcome.original_bytes,
                                compressed_bytes: outcome.compressed_bytes,
                                format_changed: outcome.format_changed,
                                output_path: outcome.output_path,
                            });
                        }
                        Err(CoreError::Cancelled) => {
                            cancelled.fetch_add(1, Ordering::Relaxed);
                            let _ = evt_tx.send(BatchEvent::ItemCancelled { item_id: item.id });
                        }
                        Err(err) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            let _ = evt_tx.send(BatchEvent::ItemFailed {
                                item_id: item.id,
                                error: err.to_string(),
                            });
                        }
                    }
                });
            });

            let final_dir = last_output_dir
                .into_inner()
                .unwrap_or_else(|p| p.into_inner());
            let _ = evt_tx.send(BatchEvent::BatchComplete {
                total,
                succeeded: succeeded.load(Ordering::Relaxed),
                optimized: optimized.load(Ordering::Relaxed),
                written_count: written_count.load(Ordering::Relaxed),
                cancelled: cancelled.load(Ordering::Relaxed),
                failed: failed.load(Ordering::Relaxed),
                total_original_bytes: total_original_bytes.load(Ordering::Relaxed),
                total_output_bytes: total_output_bytes.load(Ordering::Relaxed),
                last_output_dir: final_dir,
            });
        });

    evt_rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use squozi_core::compute_cta_state;

    #[test]
    fn select_batch_item_ids_respects_cta_modes_and_skips_errors_in_compress_new() {
        let items = vec![
            (1, QueueItemStatus::Done),
            (2, QueueItemStatus::Optimized),
            (3, QueueItemStatus::Pending),
            (4, QueueItemStatus::Cancelled),
            (5, QueueItemStatus::Error("corrupt".to_string())),
        ];

        assert_eq!(select_batch_item_ids(&items, CtaKind::Compress), vec![3]);
        assert_eq!(
            select_batch_item_ids(&items, CtaKind::CompressNew),
            vec![3, 4],
            "CompressNew must include Pending + Cancelled and skip Error/Done/Optimized"
        );
        assert_eq!(
            select_batch_item_ids(&items, CtaKind::RecompressAll),
            vec![1, 2, 3, 4, 5],
            "RecompressAll must include every item including Error"
        );
        assert!(select_batch_item_ids(&items, CtaKind::Disabled).is_empty());
        assert!(select_batch_item_ids(&items, CtaKind::Cancel).is_empty());
    }

    #[test]
    fn cta_transitions_after_cancel_and_settings_dirty() {
        // After a cancelled run: has_completed_run = true, settings_dirty_after_run = false
        let after_cancel = vec![
            QueueItemStatus::Done,
            QueueItemStatus::Cancelled,
            QueueItemStatus::Error("bad".to_string()),
        ];
        let cta = compute_cta_state(&after_cancel, false, true, false);
        assert_eq!(cta.kind, CtaKind::CompressNew);
        assert_eq!(cta.label, "Compress New (1)");

        // User modifies settings -> settings_dirty_after_run = true -> Re-compress All (Total)
        let cta_dirty = compute_cta_state(&after_cancel, false, true, true);
        assert_eq!(cta_dirty.kind, CtaKind::RecompressAll);
        assert_eq!(cta_dirty.label, "Re-compress All (3)");
    }

    #[test]
    fn strip_verbatim_prefix_cleans_windows_paths_for_explorer() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\D:\Photos\Squozi")),
            PathBuf::from(r"D:\Photos\Squozi")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\out")),
            PathBuf::from(r"\\server\share\out")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"D:\Photos\Squozi")),
            PathBuf::from(r"D:\Photos\Squozi")
        );
    }
}
