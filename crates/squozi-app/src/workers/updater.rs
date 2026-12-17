//! Background Velopack Auto-Update Lane (`std::thread` + `crossbeam-channel`, zero `tokio`).
//!
//! Uses `velopack = "1.2.161"` (`GithubSource` by default, or `FileSource` when
//! `SQUOZI_UPDATE_FEED_DIR` is set for offline verification). Never blocks the GPUI foreground
//! UI thread and enforces a strict guard preventing app restarts while a batch run is active.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use velopack::{UpdateCheck, UpdateInfo, UpdateManager, sources};

/// Default GitHub Releases repository URL for Squozi auto-updates.
pub const DEFAULT_GITHUB_REPO_URL: &str = "https://github.com/cong9203/squozi";

/// Optional environment variable pointing to a local Velopack release directory (`FileSource`)
/// for offline update verification.
pub const LOCAL_FEED_DIR_ENV: &str = "SQUOZI_UPDATE_FEED_DIR";

/// Pure, unit-testable lifecycle state for Velopack auto-updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable {
        version: String,
        release_notes: Option<String>,
    },
    Downloading {
        version: String,
        progress: u8,
    },
    ReadyToRestart {
        version: String,
    },
    NotInstalled,
    Error(String),
}

impl UpdateStatus {
    /// Returns `true` when an actionable update is available or downloaded and ready to apply.
    #[must_use]
    pub const fn has_pending_update(&self) -> bool {
        matches!(
            self,
            Self::UpdateAvailable { .. } | Self::ReadyToRestart { .. }
        )
    }
}

/// Strict batch-safety guard: returns `true` ONLY when an update is downloaded and ready to
/// apply AND no batch compression run is active.
#[must_use]
pub const fn can_restart_for_update(status: &UpdateStatus, batch_running: bool) -> bool {
    matches!(status, UpdateStatus::ReadyToRestart { .. }) && !batch_running
}

/// Maps a [`velopack::Error`] to a calm, user-facing [`UpdateStatus`] without exposing raw
/// Rust debug traces or panicking.
#[must_use]
pub fn map_velopack_error(err: &velopack::Error) -> UpdateStatus {
    match err {
        velopack::Error::NotInstalled(_) => UpdateStatus::NotInstalled,
        velopack::Error::Network(_) => UpdateStatus::Error(
            "Could not reach update server. Check your internet connection.".to_string(),
        ),
        velopack::Error::ChecksumInvalid(..) => {
            UpdateStatus::Error("Downloaded update failed checksum verification.".to_string())
        }
        velopack::Error::SizeInvalid(..) => {
            UpdateStatus::Error("Downloaded update failed size verification.".to_string())
        }
        velopack::Error::Io(io_err) => UpdateStatus::Error(format!("Update I/O error: {io_err}")),
        other => UpdateStatus::Error(format!("Update failed: {other}")),
    }
}

/// Commands sent from the UI thread to the background updater worker.
pub enum UpdaterCommand {
    CheckForUpdates,
    DownloadUpdate,
    ApplyAndRestart,
    Shutdown,
}

/// Events streamed from the background updater worker back to the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdaterEvent {
    StatusChanged(UpdateStatus),
}

/// Handle to the dedicated `squozi-updater` background thread.
pub struct UpdaterWorker {
    cmd_tx: Sender<UpdaterCommand>,
}

impl UpdaterWorker {
    /// Spawns the dedicated `squozi-updater` thread and returns `(worker, event_rx)`.
    #[must_use]
    pub fn spawn(batch_running: Arc<AtomicBool>) -> (Self, Receiver<UpdaterEvent>) {
        let (cmd_tx, cmd_rx) = unbounded::<UpdaterCommand>();
        let (evt_tx, evt_rx) = unbounded::<UpdaterEvent>();

        let _ = thread::Builder::new()
            .name("squozi-updater".to_string())
            .spawn(move || {
                updater_thread_loop(cmd_rx, evt_tx, batch_running);
            });

        (Self { cmd_tx }, evt_rx)
    }

    /// Requests a background check for updates.
    pub fn check_for_updates(&self) {
        let _ = self.cmd_tx.send(UpdaterCommand::CheckForUpdates);
    }

    /// Requests downloading the previously discovered update package.
    pub fn download_update(&self) {
        let _ = self.cmd_tx.send(UpdaterCommand::DownloadUpdate);
    }

    /// Requests applying the downloaded update and restarting Squozi.
    pub fn apply_and_restart(&self) {
        let _ = self.cmd_tx.send(UpdaterCommand::ApplyAndRestart);
    }

    /// Gracefully shuts down the background updater thread.
    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(UpdaterCommand::Shutdown);
    }
}

fn create_update_manager() -> Result<UpdateManager, velopack::Error> {
    if let Some(raw_dir) = std::env::var_os(LOCAL_FEED_DIR_ENV) {
        let feed_dir = PathBuf::from(raw_dir);
        if !feed_dir.as_os_str().is_empty() {
            let source = sources::FileSource::new(feed_dir);
            return UpdateManager::new(source, None, None);
        }
    }

    let source = sources::GithubSource::new(DEFAULT_GITHUB_REPO_URL, None, false);
    UpdateManager::new(source, None, None)
}

fn extract_release_notes(info: &UpdateInfo) -> Option<String> {
    let trimmed = info.TargetFullRelease.NotesMarkdown.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn emit_status(evt_tx: &Sender<UpdaterEvent>, status: UpdateStatus) {
    let _ = evt_tx.send(UpdaterEvent::StatusChanged(status));
}

fn updater_thread_loop(
    cmd_rx: Receiver<UpdaterCommand>,
    evt_tx: Sender<UpdaterEvent>,
    batch_running: Arc<AtomicBool>,
) {
    let mut cached_manager: Option<UpdateManager> = None;
    let mut pending_update: Option<UpdateInfo> = None;

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            UpdaterCommand::Shutdown => break,
            UpdaterCommand::CheckForUpdates => {
                emit_status(&evt_tx, UpdateStatus::Checking);
                let manager = match cached_manager.clone() {
                    Some(um) => um,
                    None => match create_update_manager() {
                        Ok(um) => {
                            cached_manager = Some(um.clone());
                            um
                        }
                        Err(err) => {
                            emit_status(&evt_tx, map_velopack_error(&err));
                            continue;
                        }
                    },
                };

                match manager.check_for_updates() {
                    Ok(UpdateCheck::RemoteIsEmpty | UpdateCheck::NoUpdateAvailable) => {
                        pending_update = None;
                        emit_status(&evt_tx, UpdateStatus::UpToDate);
                    }
                    Ok(UpdateCheck::UpdateAvailable(info)) => {
                        let version = info.TargetFullRelease.Version.clone();
                        let release_notes = extract_release_notes(&info);
                        pending_update = Some(*info);
                        emit_status(
                            &evt_tx,
                            UpdateStatus::UpdateAvailable {
                                version,
                                release_notes,
                            },
                        );
                    }
                    Err(err) => {
                        emit_status(&evt_tx, map_velopack_error(&err));
                    }
                }
            }
            UpdaterCommand::DownloadUpdate => {
                let Some(manager) = cached_manager.clone() else {
                    emit_status(&evt_tx, UpdateStatus::NotInstalled);
                    continue;
                };
                let Some(update_info) = pending_update.clone() else {
                    emit_status(&evt_tx, UpdateStatus::UpToDate);
                    continue;
                };
                let version = update_info.TargetFullRelease.Version.clone();
                emit_status(
                    &evt_tx,
                    UpdateStatus::Downloading {
                        version: version.clone(),
                        progress: 0,
                    },
                );

                // `download_updates` blocks synchronously while writing to `std::sync::mpsc::Sender<i16>`.
                // Spawn a short-lived helper thread to read progress concurrently and forward throttled
                // UI events over `crossbeam-channel`, then join once `download_updates` returns.
                let (prog_tx, prog_rx) = mpsc::channel::<i16>();
                let evt_tx_progress = evt_tx.clone();
                let version_progress = version.clone();
                let progress_handle = thread::Builder::new()
                    .name("squozi-update-progress".to_string())
                    .spawn(move || {
                        let mut last_pct: u8 = 0;
                        let mut last_emit = Instant::now();
                        while let Ok(raw_pct) = prog_rx.recv() {
                            let pct = raw_pct.clamp(0, 100) as u8;
                            if pct == last_pct {
                                continue;
                            }
                            let should_emit = pct == 100
                                || pct.saturating_sub(last_pct) >= 2
                                || last_emit.elapsed() >= Duration::from_millis(50);
                            if should_emit {
                                last_pct = pct;
                                last_emit = Instant::now();
                                emit_status(
                                    &evt_tx_progress,
                                    UpdateStatus::Downloading {
                                        version: version_progress.clone(),
                                        progress: pct,
                                    },
                                );
                            }
                        }
                    });

                let dl_result = manager.download_updates(&update_info, Some(prog_tx));
                if let Ok(handle) = progress_handle {
                    let _ = handle.join();
                }

                match dl_result {
                    Ok(()) => {
                        emit_status(&evt_tx, UpdateStatus::ReadyToRestart { version });
                    }
                    Err(err) => {
                        emit_status(&evt_tx, map_velopack_error(&err));
                    }
                }
            }
            UpdaterCommand::ApplyAndRestart => {
                // Defense-in-depth batch guard: never terminate/restart while a batch is active.
                if batch_running.load(Ordering::SeqCst) {
                    continue;
                }
                let Some(manager) = cached_manager.clone() else {
                    emit_status(&evt_tx, UpdateStatus::NotInstalled);
                    continue;
                };
                let Some(update_info) = pending_update.clone() else {
                    emit_status(&evt_tx, UpdateStatus::UpToDate);
                    continue;
                };
                if let Err(err) = manager.apply_updates_and_restart(&update_info) {
                    emit_status(&evt_tx, map_velopack_error(&err));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_restart_for_update_enforces_ready_status_and_idle_batch() {
        let ready = UpdateStatus::ReadyToRestart {
            version: "0.2.0".to_string(),
        };
        assert!(can_restart_for_update(&ready, false));
        assert!(!can_restart_for_update(&ready, true));

        let non_ready_states = [
            UpdateStatus::Idle,
            UpdateStatus::Checking,
            UpdateStatus::UpToDate,
            UpdateStatus::UpdateAvailable {
                version: "0.2.0".to_string(),
                release_notes: None,
            },
            UpdateStatus::Downloading {
                version: "0.2.0".to_string(),
                progress: 65,
            },
            UpdateStatus::NotInstalled,
            UpdateStatus::Error("offline".to_string()),
        ];

        for state in &non_ready_states {
            assert!(!can_restart_for_update(state, false));
            assert!(!can_restart_for_update(state, true));
        }
    }

    #[test]
    fn has_pending_update_flags_only_actionable_updates() {
        assert!(!UpdateStatus::Idle.has_pending_update());
        assert!(!UpdateStatus::Checking.has_pending_update());
        assert!(!UpdateStatus::UpToDate.has_pending_update());
        assert!(!UpdateStatus::NotInstalled.has_pending_update());
        assert!(!UpdateStatus::Error("err".to_string()).has_pending_update());
        assert!(
            !UpdateStatus::Downloading {
                version: "0.2.0".to_string(),
                progress: 40,
            }
            .has_pending_update()
        );
        assert!(
            UpdateStatus::UpdateAvailable {
                version: "0.2.0".to_string(),
                release_notes: Some("Bug fixes".to_string()),
            }
            .has_pending_update()
        );
        assert!(
            UpdateStatus::ReadyToRestart {
                version: "0.2.0".to_string(),
            }
            .has_pending_update()
        );
    }

    #[test]
    fn map_velopack_error_maps_not_installed_cleanly() {
        let not_installed = velopack::Error::NotInstalled("missing Update.exe".to_string());
        assert_eq!(
            map_velopack_error(&not_installed),
            UpdateStatus::NotInstalled
        );

        let io_err = velopack::Error::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "access denied",
        ));
        match map_velopack_error(&io_err) {
            UpdateStatus::Error(msg) => assert!(msg.contains("access denied")),
            other => panic!("expected Error variant, got {other:?}"),
        }
    }

    #[test]
    fn standalone_build_create_update_manager_reports_not_installed() {
        // Test binaries run from target/debug/deps (outside a Velopack install),
        // so UpdateManager::new must fail gracefully and map to UpdateStatus::NotInstalled.
        let err = create_update_manager()
            .err()
            .expect("test binary should not be detected as Velopack-installed");
        assert_eq!(map_velopack_error(&err), UpdateStatus::NotInstalled);
    }
}
