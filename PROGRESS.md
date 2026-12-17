# Squozi — Project Progress & Handoff

## 1. Current Snapshot
- **Active Phase:** Batch Processing Engine Complete -> Ready for Settings Window, Persistence & Recycle Bin Overwrite Protection
- **Last Completed Brief:** `Brief #04` — Dedicated `rayon` Batch Processing Lane (`clamp(cpus/2, 2, 4)`), pure-Rust output path resolution, thread-safe `DestinationRegistry` collision safety, atomic `.squozi.tmp` writes with RAII `TempFileGuard`, `Already Optimized` policy, full CTA Lifecycle with progress bar & control locking, and Windows Explorer `Output` launcher
- **Next Up Brief:** `Brief #05 — Settings Window, Persistence, Velopack Portable Storage & COM Recycle Bin Overwrite Protection`
- **Workspace Baseline:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo tree -p squozi-core`, and `SQUOZI_SMOKE_EXIT_MS=1000` verified green

## 2. Milestone Tracker
| Brief | Status | Key Deliverables & Locked Decisions |
| :--- | :--- | :--- |
| `Brief #01` (`#01-GPUI.1`–`#01-GPUI.8`, typography/shell) | `Done` (`5aae794`) | `gpui-ce = "=0.3.0"` shell, 2-card Clear Optical layout, 3 glass presets, Inter typography, `WindowControlArea` |
| `Brief #02` (`squozi-core` imaging & presets) | `Done` (`f100346`) | 5-in/3-out pipeline (`detect_format`, `decode_image`, `encode_image`, `compress_bytes`), presets truth table, ICC + TIFF `II`/`MM` GPS stripper |
| `Brief #03` / `Brief #03.1` (Production Controls, Live Preview & Ingestion) | `Done` | `OutputMode`, `QueueItemStatus`, CTA Lifecycle State Machine, Option B dynamic controls & preset->custom snapshot handoff, streaming `IngestionWorker`, progressive 2-stage `PreviewWorker`, strict `.truncate()` Queue rows, `100%` loading zoom, `[profile.dev.package."*"] opt-level = 2` |
| `Brief #04` (Batch Engine, Atomic Write & CTA Lifecycle) | `Done` | Dedicated `rayon::ThreadPool` (`workers/batch.rs`), `squozi-core::batch` (`resolve_output_target`, `DestinationRegistry`, `write_bytes_atomically` + `TempFileGuard`, `Already Optimized`), full CTA Lifecycle (`Compress` -> `Cancel` -> `Compressed`/`Compress New`/`Re-compress All`), mid-batch control lock, Explorer `Output` button (verbatim `\\?\` stripped) |
| `Brief #05` | `Pending` | Settings Window, Persistence, Velopack Portable Storage & COM `IFileOperation` Recycle Bin Overwrite Protection |
| `Brief #06` | `Pending` | Polish, Packaging, Auto-Update & Release Readiness |

## 3. Locked Invariants (Never Regress)
- **2-Crate Separation:** `crates/squozi-core` is pure Rust with **zero** `gpui`, `gpui_platform`, `rfd`, `walkdir`, `rayon`, `tokio`, or Win32 GUI dependencies; all UI, OS dialogs, and Rayon thread-pool execution live in `crates/squozi-app`.
- **`gpui-ce = "=0.3.0"` Rendering:** Use BGRA `RenderImage` buffers; NEVER combine `.opacity(<1.0)` with `.backdrop_blur(...)` (even when locking controls mid-batch).
- **2-Card Geometry & Glass Scope:** `.backdrop_blur(...)` is restricted to the 2 main workspace cards and small Preview Floating Pills (`<= 24px`). Layer 0 is strictly internal ambient tint.
- **Typography & Focus:** Geist + Inter (`tnum`) font pairing and locked optical scale; focus states use a crisp `1.5px` solid `accent-core` border.
- **3-Lane Threading (Zero `tokio`, Non-Blocking UI):** Dedicated `std::thread` workers (`Ingestion`, `Live Preview`) + bounded `rayon::ThreadPool` (`Batch`), all bridged via `crossbeam-channel` drained on `cx.background_executor()`.
- **Atomic File Safety & Explorer Paths:** All writes use sibling `.squozi.tmp` + `flush()` + `sync_data()` + `rename` with RAII `TempFileGuard` cleanup. Always strip `\\?\` verbatim prefixes before invoking `explorer.exe`.
- **License-Safe Crate Matrix:** MIT / Apache-2.0 / Unlicense only; zero GPL/AGPL/LGPL crates.

## 4. Handoff Notes for Next Brief (`Brief #05`)
- **Overwrite Mode Hook:** `resolve_output_target` (`crates/squozi-core/src/batch.rs`) and `WorkspaceView::start_or_cancel_batch` currently block `OutputMode::Overwrite` non-destructively; replace with the opaque Overwrite Confirmation Modal (`Cancel` default focus; `Enter` disabled) and COM `IFileOperation` (`windows = "=0.101.0"`, `FOFX_RECYCLEONDELETE` + `IFileOperationProgressSink`) in Brief #05.
- **Configurable Batch Workers:** `BatchRunConfig.worker_threads` already accepts any count clamped to `1..=max_allowed_workers()` (`min(logical_cpus, 8)`) for `Settings -> Performance`.
- **Settings Button Hook:** Card 2 top-bar `Settings` glass button (`on_settings` in `workspace.rs`) is ready to open `SettingsWindow`.
