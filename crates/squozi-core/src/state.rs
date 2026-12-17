//! Pure-Rust workspace state models, OutputMode, QueueItemStatus, CTA Lifecycle State Machine,
//! and human-readable byte/savings formatting helpers.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Default subfolder name for [`OutputMode::Subfolder`].
pub const DEFAULT_SUBFOLDER_NAME: &str = "Squozi";
/// Default filename suffix for [`OutputMode::Suffix`].
pub const DEFAULT_FILENAME_SUFFIX: &str = "-squozi";

/// Discriminant for [`OutputMode`] used by UI selectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum OutputModeKind {
    #[default]
    Subfolder,
    Suffix,
    CustomFolder,
    Overwrite,
}

impl OutputModeKind {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Subfolder, "Subfolder"),
        (Self::Suffix, "Suffix"),
        (Self::CustomFolder, "Custom Folder"),
        (Self::Overwrite, "Overwrite"),
    ];
}

/// Destination write strategy for compressed outputs.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OutputMode {
    /// Save into a subfolder inside each source file's directory (default `"Squozi"`).
    Subfolder { name: String },
    /// Save beside each source file with a filename suffix (default `"-squozi"`).
    Suffix { suffix: String },
    /// Save into a user-selected directory with optional relative folder structure preservation.
    CustomFolder {
        path: Option<PathBuf>,
        preserve_structure: bool,
    },
    /// Replace original files in-place (protected via Windows Recycle Bin in Brief #04/#05).
    Overwrite,
}

impl Default for OutputMode {
    fn default() -> Self {
        Self::default_subfolder()
    }
}

impl OutputMode {
    #[must_use]
    pub fn default_subfolder() -> Self {
        Self::Subfolder {
            name: DEFAULT_SUBFOLDER_NAME.to_string(),
        }
    }

    #[must_use]
    pub fn default_suffix() -> Self {
        Self::Suffix {
            suffix: DEFAULT_FILENAME_SUFFIX.to_string(),
        }
    }

    #[must_use]
    pub const fn default_custom_folder() -> Self {
        Self::CustomFolder {
            path: None,
            preserve_structure: true,
        }
    }

    #[must_use]
    pub const fn kind(&self) -> OutputModeKind {
        match self {
            Self::Subfolder { .. } => OutputModeKind::Subfolder,
            Self::Suffix { .. } => OutputModeKind::Suffix,
            Self::CustomFolder { .. } => OutputModeKind::CustomFolder,
            Self::Overwrite => OutputModeKind::Overwrite,
        }
    }
}

/// Lifecycle status of a single item in the compression queue.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum QueueItemStatus {
    #[default]
    Pending,
    Compressing,
    Done,
    Optimized,
    Cancelled,
    Error(String),
}

/// Semantic kind of the Primary CTA button in Card 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CtaKind {
    Disabled,
    Compress,
    Cancel,
    CompressNew,
    RecompressAll,
}

/// Resolved Primary CTA button state produced by [`compute_cta_state`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtaState {
    pub label: String,
    pub enabled: bool,
    pub kind: CtaKind,
}

/// Pure CTA Lifecycle State Machine (`docs/ARCHITECTURE.md` Section 3.2).
///
/// - Empty queue -> `Disabled("Compress")`
/// - Batch running -> `Running("Cancel")` (locks compression controls)
/// - Settings changed after a completed run -> `Ready("Re-compress All (Total)")` (includes `Error`)
/// - New `Pending` or `Cancelled` items remain after a run -> `Ready("Compress New (N)")` (skips `Error`)
/// - All items finished with unchanged settings -> `Disabled("Compressed (N)")`
/// - Initial queued items before first run -> `Ready("Compress (N)")`
#[must_use]
pub fn compute_cta_state(
    statuses: &[QueueItemStatus],
    batch_running: bool,
    has_completed_run: bool,
    settings_dirty_after_run: bool,
) -> CtaState {
    if statuses.is_empty() {
        return CtaState {
            label: "Compress".to_string(),
            enabled: false,
            kind: CtaKind::Disabled,
        };
    }

    if batch_running {
        return CtaState {
            label: "Cancel".to_string(),
            enabled: true,
            kind: CtaKind::Cancel,
        };
    }

    if has_completed_run {
        if settings_dirty_after_run {
            return CtaState {
                label: format!("Re-compress All ({})", statuses.len()),
                enabled: true,
                kind: CtaKind::RecompressAll,
            };
        }

        let new_or_cancelled = statuses
            .iter()
            .filter(|s| matches!(s, QueueItemStatus::Pending | QueueItemStatus::Cancelled))
            .count();
        if new_or_cancelled > 0 {
            return CtaState {
                label: format!("Compress New ({new_or_cancelled})"),
                enabled: true,
                kind: CtaKind::CompressNew,
            };
        }

        let completed = statuses
            .iter()
            .filter(|s| matches!(s, QueueItemStatus::Done | QueueItemStatus::Optimized))
            .count();
        return CtaState {
            label: format!("Compressed ({completed})"),
            enabled: false,
            kind: CtaKind::Disabled,
        };
    }

    CtaState {
        label: format!("Compress ({})", statuses.len()),
        enabled: true,
        kind: CtaKind::Compress,
    }
}

/// Formats a byte count into a concise human-readable string (`842 B`, `148 KB`, `3.42 MB`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        let kb = b / KB;
        if kb >= 100.0 {
            format!("{kb:.0} KB")
        } else {
            format!("{kb:.1} KB")
        }
    } else {
        format!("{bytes} B")
    }
}

/// Computes the display badge string and `is_optimized` flag for a live-previewed or compressed item.
///
/// When `!format_changed && compressed_bytes >= original_bytes`, returns `("Optimized", true)`.
/// Otherwise returns a signed percentage delta (e.g. `"-62%"` or `"+14%"`, `false`).
#[must_use]
pub fn format_savings_delta(
    original_bytes: u64,
    compressed_bytes: u64,
    format_changed: bool,
) -> (String, bool) {
    if !format_changed && compressed_bytes >= original_bytes {
        return ("Optimized".to_string(), true);
    }
    if original_bytes == 0 {
        return ("0%".to_string(), false);
    }
    let diff = compressed_bytes as f64 - original_bytes as f64;
    let pct = (diff / original_bytes as f64) * 100.0;
    let rounded = pct.round() as i64;
    if rounded <= 0 {
        (format!("{rounded}%"), false)
    } else {
        (format!("+{rounded}%"), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_mode_defaults_match_spec() {
        assert_eq!(
            OutputMode::default(),
            OutputMode::Subfolder {
                name: "Squozi".to_string(),
            }
        );
        assert_eq!(
            OutputMode::default_suffix(),
            OutputMode::Suffix {
                suffix: "-squozi".to_string(),
            }
        );
        assert_eq!(
            OutputMode::default_custom_folder(),
            OutputMode::CustomFolder {
                path: None,
                preserve_structure: true,
            }
        );
        assert_eq!(OutputMode::Overwrite.kind(), OutputModeKind::Overwrite);
    }

    #[test]
    fn cta_lifecycle_covers_all_six_states() {
        // 1. Empty queue -> Disabled("Compress")
        let empty = compute_cta_state(&[], false, false, false);
        assert_eq!(empty.kind, CtaKind::Disabled);
        assert!(!empty.enabled);
        assert_eq!(empty.label, "Compress");

        // 2. Pending / initial items -> Ready("Compress (N)")
        let initial = compute_cta_state(
            &[QueueItemStatus::Pending, QueueItemStatus::Pending],
            false,
            false,
            false,
        );
        assert_eq!(initial.kind, CtaKind::Compress);
        assert!(initial.enabled);
        assert_eq!(initial.label, "Compress (2)");

        // 3. Batch running -> Running("Cancel")
        let running = compute_cta_state(
            &[QueueItemStatus::Compressing, QueueItemStatus::Pending],
            true,
            false,
            false,
        );
        assert_eq!(running.kind, CtaKind::Cancel);
        assert!(running.enabled);
        assert_eq!(running.label, "Cancel");

        // 4. All done / optimized -> Disabled("Compressed (N)")
        let done = compute_cta_state(
            &[
                QueueItemStatus::Done,
                QueueItemStatus::Optimized,
                QueueItemStatus::Done,
            ],
            false,
            true,
            false,
        );
        assert_eq!(done.kind, CtaKind::Disabled);
        assert!(!done.enabled);
        assert_eq!(done.label, "Compressed (3)");

        // 5. New files added or Cancelled items remain -> Ready("Compress New (N)") skipping Error
        let added_or_cancelled = compute_cta_state(
            &[
                QueueItemStatus::Done,
                QueueItemStatus::Pending,
                QueueItemStatus::Cancelled,
                QueueItemStatus::Error("corrupt".to_string()),
            ],
            false,
            true,
            false,
        );
        assert_eq!(added_or_cancelled.kind, CtaKind::CompressNew);
        assert!(added_or_cancelled.enabled);
        assert_eq!(added_or_cancelled.label, "Compress New (2)");

        // 6. Settings changed after a run -> Ready("Re-compress All (Total)") including Error
        let dirty = compute_cta_state(
            &[
                QueueItemStatus::Done,
                QueueItemStatus::Optimized,
                QueueItemStatus::Error("corrupt".to_string()),
            ],
            false,
            true,
            true,
        );
        assert_eq!(dirty.kind, CtaKind::RecompressAll);
        assert!(dirty.enabled);
        assert_eq!(dirty.label, "Re-compress All (3)");
    }

    #[test]
    fn byte_and_savings_formatting() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(256 * 1024), "256 KB");
        assert_eq!(format_bytes(3_586_129), "3.42 MB");

        assert_eq!(
            format_savings_delta(1000, 1050, false),
            ("Optimized".to_string(), true)
        );
        assert_eq!(
            format_savings_delta(1000, 1000, false),
            ("Optimized".to_string(), true)
        );
        assert_eq!(
            format_savings_delta(1000, 1200, true),
            ("+20%".to_string(), false)
        );
        assert_eq!(
            format_savings_delta(1000, 380, false),
            ("-62%".to_string(), false)
        );
    }
}
