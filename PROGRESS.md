# Squozi — Project Progress & Handoff

## 1. Current Snapshot
- **Active Phase:** Settings Window, Persistent Storage & COM Recycle Bin Overwrite Protection Complete -> Ready for Release Packaging & Auto-Update
- **Last Completed Brief:** `Brief #05` — Pure-Rust `AppSettings` (`.portable` + Velopack `current\` parent rule, atomic `.tmp`/`.bak` recovery), single-instance 100% opaque 6-tab `SettingsWindow` (`780x540`) with live sync + Option 1 new-session defaults, STA-safe Windows COM `IFileOperation` Recycle Bin (`windows = "0.62.2"`), and opaque Overwrite Confirmation Modal (`Cancel` default, `Enter` blocked)
- **Next Up Brief:** `Brief #06 — Polish, Velopack Packaging, Auto-Update & Release Readiness`
- **Workspace Baseline:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo tree -p squozi-core`, and `SQUOZI_SMOKE_EXIT_MS=1000` verified green

## 2. Milestone Tracker
| Brief | Status | Key Deliverables & Locked Decisions |
| :--- | :--- | :--- |
| `Brief #01` (`#01-GPUI.1`–`#01-GPUI.8`, typography/shell) | `Done` (`5aae794`) | `gpui-ce = "=0.3.0"` shell, 2-card Clear Optical layout, 3 glass presets, Inter typography, `WindowControlArea` |
| `Brief #02` (`squozi-core` imaging & presets) | `Done` (`f100346`) | 5-in/3-out pipeline (`detect_format`, `decode_image`, `encode_image`, `compress_bytes`), presets truth table, ICC + TIFF `II`/`MM` GPS stripper |
| `Brief #03` / `Brief #03.1` (Production Controls, Live Preview & Ingestion) | `Done` | `OutputMode`, `QueueItemStatus`, CTA Lifecycle State Machine, Option B dynamic controls & preset->custom snapshot handoff, streaming `IngestionWorker`, progressive 2-stage `PreviewWorker`, strict `.truncate()` Queue rows, `100%` loading zoom, `[profile.dev.package."*"] opt-level = 2` |
| `Brief #04` (Batch Engine, Atomic Write & CTA Lifecycle) | `Done` | Dedicated `rayon::ThreadPool` (`workers/batch.rs`), `squozi-core::batch` (`resolve_output_target`, `DestinationRegistry`, `write_bytes_atomically` + `TempFileGuard`, `Already Optimized`), full CTA Lifecycle (`Compress` -> `Cancel` -> `Compressed`/`Compress New`/`Re-compress All`), mid-batch control lock, Explorer `Output` button |
| `Brief #05` (`SettingsWindow`, `settings.json` & Overwrite Protection) | `Done` | `squozi-core::settings` (`AppSettings`, `.portable` + `current\` parent rule, atomic `.tmp`/`.bak`), `process_batch_item_with_recycler`, STA-safe COM `IFileOperation` Recycle Bin (`windows = "0.62.2"`), single-instance opaque 6-tab `SettingsWindow`, opaque Overwrite Confirmation Modal (`Cancel` default, `Enter` blocked) |
| `Brief #06` | `Pending` | Polish, Velopack Packaging, Auto-Update & Release Readiness |

## 3. Locked Invariants (Never Regress)
- **2-Crate Separation:** `crates/squozi-core` is pure Rust with **zero** `gpui`, `gpui_platform`, `windows`, `rfd`, `walkdir`, `rayon`, or `tokio` dependencies; all UI, OS dialogs, COM Recycle Bin, and Rayon execution live in `crates/squozi-app`.
- **`gpui-ce = "=0.3.0"` Rendering:** Use BGRA `RenderImage` buffers; NEVER combine `.opacity(<1.0)` with `.backdrop_blur(...)`. `SettingsWindow` and `OverwriteConfirmationModal` are 100% opaque (`0` glass).
- **2-Card Geometry & Glass Scope:** `.backdrop_blur(...)` is restricted to the 2 main workspace cards and small Preview Floating Pills (`<= 24px`). Layer 0 is strictly internal ambient tint.
- **Typography & Focus:** Geist + Inter (`tnum`) font pairing and locked optical scale; focus states use a crisp `1.5px` solid `accent-core` border.
- **3-Lane Threading (Zero `tokio`, Non-Blocking UI):** Dedicated `std::thread` workers (`Ingestion`, `Live Preview`) + bounded `rayon::ThreadPool` (`Batch`), all bridged via `crossbeam-channel` drained on `cx.background_executor()`.
- **Safe Overwrite & COM STA Drop Order:** Always write `.squozi.tmp` first, check cancellation, move original to Recycle Bin via STA `IFileOperation` (dropping COM interfaces before `CoUninitialize()`), and abort without touching the original if recycling fails.
- **License-Safe Crate Matrix:** MIT / Apache-2.0 / Unlicense only; zero GPL/AGPL/LGPL crates.

## 4. Handoff Notes for Next Brief (`Brief #06`)
- **Velopack Update Hook:** `SettingsWindow -> About` has the `"Check for Updates"` button ready to wire to `velopack = "1.2.161"` `GitHubSource`, honoring the strict rule to never restart while `WorkspaceView::batch_running == true`.
- **Portable Storage Ready:** `resolve_settings_paths_from` already resolves `.portable` in both `exe_dir` and the parent folder outside Velopack's `current\`.
