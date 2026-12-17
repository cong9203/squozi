# Squozi — Project Progress & Handoff

## 1. Current Snapshot
- **Active Phase:** v1.0 Roadmap Complete (`Brief #01`–`Brief #06` Done) — Release-Ready Windows x64 Installer & Portable Packaging Verified
- **Last Completed Brief:** `Brief #06` — Velopack `1.2.161` background `UpdaterWorker` (`GithubSource` + `SQUOZI_UPDATE_FEED_DIR` `FileSource`, real-time download progress thread, batch-running restart guard), `AppSettings::auto_check_updates`, `SettingsWindow -> About` update lifecycle UI + Card 2 Settings indicator dot, `[profile.release]` (`33.60 MB` GUI `.exe` with VersionInfo + `squozi.ico`), `scripts/package-release.ps1` (Portable ZIP `13.70 MB` + x64 Velopack `Setup.exe` `24.11 MB`), and `README.md`
- **Next Up Brief:** `None — v1 Roadmap Complete` (ready for GitHub release tag/upload when desired)
- **Workspace Baseline:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (`58/58` passed), `cargo tree -p squozi-core` (`0` forbidden crates), `SQUOZI_SMOKE_EXIT_MS=1000`, `cargo build --release -p squozi-app` (`33.60 MB`), and `scripts/package-release.ps1 -SkipBuild` verified green

## 2. Milestone Tracker
| Brief | Status | Key Deliverables & Locked Decisions |
| :--- | :--- | :--- |
| `Brief #01` (`#01-GPUI.1`–`#01-GPUI.8`, typography/shell) | `Done` (`5aae794`) | `gpui-ce = "=0.3.0"` shell, 2-card Clear Optical layout, 3 glass presets, Inter typography, `WindowControlArea` |
| `Brief #02` (`squozi-core` imaging & presets) | `Done` (`f100346`) | 5-in/3-out pipeline (`detect_format`, `decode_image`, `encode_image`, `compress_bytes`), presets truth table, ICC + TIFF `II`/`MM` GPS stripper |
| `Brief #03` / `Brief #03.1` (Production Controls, Live Preview & Ingestion) | `Done` | `OutputMode`, `QueueItemStatus`, CTA Lifecycle State Machine, Option B dynamic controls & preset->custom snapshot handoff, streaming `IngestionWorker`, progressive 2-stage `PreviewWorker`, strict `.truncate()` Queue rows, `100%` loading zoom, `[profile.dev.package."*"] opt-level = 2` |
| `Brief #04` (Batch Engine, Atomic Write & CTA Lifecycle) | `Done` | Dedicated `rayon::ThreadPool` (`workers/batch.rs`), `squozi-core::batch` (`resolve_output_target`, `DestinationRegistry`, `write_bytes_atomically` + `TempFileGuard`, `Already Optimized`), full CTA Lifecycle (`Compress` -> `Cancel` -> `Compressed`/`Compress New`/`Re-compress All`), mid-batch control lock, Explorer `Output` button |
| `Brief #05` (`SettingsWindow`, `settings.json` & Overwrite Protection) | `Done` | `squozi-core::settings` (`AppSettings`, `.portable` + `current\` parent rule, atomic `.tmp`/`.bak`), `process_batch_item_with_recycler`, STA-safe COM `IFileOperation` Recycle Bin (`windows = "0.62.2"`), single-instance opaque 6-tab `SettingsWindow`, opaque Overwrite Confirmation Modal (`Cancel` default, `Enter` blocked) |
| `Brief #06` (Velopack Auto-Update, Release Packaging & Final QA) | `Done` | `AppSettings::auto_check_updates`, `workers/updater.rs` (`UpdateStatus`, `UpdaterWorker`, `can_restart_for_update`), `SettingsWindow -> About` update UI + Card 2 indicator dot, `build.rs` VersionInfo metadata, `[profile.release]` (`33.60 MB`), `scripts/package-release.ps1` (Portable ZIP + x64 `vpk pack`), `README.md`, `58/58` tests green |

## 3. Locked Invariants (Never Regress)
- **2-Crate Separation:** `crates/squozi-core` is pure Rust with **zero** `gpui`, `gpui_platform`, `windows`, `rfd`, `walkdir`, `rayon`, or `tokio` dependencies; all UI, OS dialogs, COM Recycle Bin, and Rayon execution live in `crates/squozi-app`.
- **`gpui-ce = "=0.3.0"` Rendering:** Use BGRA `RenderImage` buffers; NEVER combine `.opacity(<1.0)` with `.backdrop_blur(...)`. `SettingsWindow` and `OverwriteConfirmationModal` are 100% opaque (`0` glass).
- **2-Card Geometry & Glass Scope:** `.backdrop_blur(...)` is restricted to the 2 main workspace cards and small Preview Floating Pills (`<= 24px`). Layer 0 is strictly internal ambient tint.
- **Typography & Focus:** Geist + Inter (`tnum`) font pairing and locked optical scale; focus states use a crisp `1.5px` solid `accent-core` border.
- **3-Lane Threading (Zero `tokio`, Non-Blocking UI):** Dedicated `std::thread` workers (`Ingestion`, `Live Preview`) + bounded `rayon::ThreadPool` (`Batch`), all bridged via `crossbeam-channel` drained on `cx.background_executor()`.
- **Safe Overwrite & COM STA Drop Order:** Always write `.squozi.tmp` first, check cancellation, move original to Recycle Bin via STA `IFileOperation` (dropping COM interfaces before `CoUninitialize()`), and abort without touching the original if recycling fails.
- **Batch-Safe Auto-Update & Separate Packaging Stages:** `UpdaterWorker` never restarts while `batch_running == true` (enforced in both UI and worker thread). `scripts/package-release.ps1` keeps `dist/stage` (for `vpk pack`, zero `.portable`) strictly separate from `dist/portable-stage` (with `.portable` for Portable ZIP).
- **License-Safe Crate Matrix:** MIT / Apache-2.0 / Unlicense only; zero GPL/AGPL/LGPL crates.

## 4. Release Handoff Notes
- **Release Artifacts Verified:** `target/release/squozi-app.exe` (`33.60 MB`, GUI subsystem, embedded `squozi.ico` + VersionInfo), `dist/Squozi-0.1.0-win-x64-portable.zip` (`13.70 MB`, `.portable` + `Squozi.exe`), and `dist/velopack/` (`Squozi-win-Setup.exe` `24.11 MB`, `Squozi-0.1.0-full.nupkg` `16.74 MB`, `releases.win.json`).
- **Publishing:** Run `powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1` after bumping `[workspace.package] version` in `Cargo.toml`, then upload `dist/velopack/*` and `dist/Squozi-<version>-win-x64-portable.zip` to GitHub Releases (`https://github.com/cong9203/squozi`).
