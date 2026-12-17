# Squozi — Project Progress & Handoff

## 1. Current Snapshot
- **Active Phase:** Production Compression Controls, Live Preview & Ingestion Lanes Complete -> Ready for Batch Execution Lane
- **Last Completed Brief:** `Brief #03.1` — Dev-profile dependency optimization (`opt-level = 2`), two-stage progressive Live Preview (`OriginalReady` -> `CompressedReady`), streaming `ScanComplete` ingestion + `Bilinear`/`CatmullRom` resize filters, strict single-line Queue filename truncation, and `100%` initial zoom fix
- **Next Up Brief:** `Brief #04 — Batch Execution Lane, Atomic File Writes & Recycle Bin Overwrite Protection`
- **Workspace Baseline:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo tree -p squozi-core`, and `SQUOZI_SMOKE_EXIT_MS=1000` verified green

## 2. Milestone Tracker
| Brief | Status | Key Deliverables & Locked Decisions |
| :--- | :--- | :--- |
| `Brief #01` (`#01-GPUI.1`–`#01-GPUI.8`, typography/shell) | `Done` (`5aae794`) | `gpui-ce = "=0.3.0"` shell, 2-card Clear Optical layout, 3 glass presets, Inter typography, `WindowControlArea` |
| `Brief #02` (`squozi-core` imaging & presets) | `Done` (`f100346`) | 5-in/3-out pipeline (`detect_format`, `decode_image`, `encode_image`, `compress_bytes`), presets truth table, ICC + TIFF `II`/`MM` GPS stripper |
| `Brief #03` / `Brief #03.1` (Production Controls, Live Preview & Ingestion) | `Done` | `OutputMode`, `QueueItemStatus`, CTA Lifecycle State Machine, Option B dynamic controls & preset->custom snapshot handoff, streaming `IngestionWorker` (`ScanComplete` + `Bilinear` `<= 96px` BGRA thumbs), progressive 2-stage `PreviewWorker` (`OriginalReady` -> `CompressedReady`, `CatmullRom` `<= 2560px` BGRA), strict `.truncate()` Queue rows, `100%` loading zoom, `[profile.dev.package."*"] opt-level = 2` |
| `Brief #04` | `Pending` | Batch Execution Lane, Atomic File Writes & Recycle Bin Overwrite Protection |
| `Brief #05` | `Pending` | Settings Window, Persistence & Velopack Portable Storage |
| `Brief #06` | `Pending` | Polish, Packaging, Auto-Update & Release Readiness |

## 3. Locked Invariants (Never Regress)
- **2-Crate Separation:** `crates/squozi-core` is pure Rust with **zero** `gpui`, `gpui_platform`, `rfd`, `walkdir`, or Win32 GUI dependencies; all UI and OS dialogs live in `crates/squozi-app`.
- **`gpui-ce = "=0.3.0"` Rendering:** Use BGRA `RenderImage` buffers; NEVER combine `.opacity(<1.0)` with `.backdrop_blur(...)`.
- **2-Card Geometry & Glass Scope:** `.backdrop_blur(...)` is restricted to the 2 main workspace cards and small Preview Floating Pills (`<= 24px`). Layer 0 is strictly internal ambient tint (no Windows DWM Acrylic/Mica, no blur on buttons/popups/modals/queue items).
- **Typography & Focus:** Geist + Inter (`tnum`) font pairing and locked optical scale; focus states use a crisp `1.5px` solid `accent-core` border (zero blurred focus glow).
- **3-Lane Threading (Zero `tokio`, Non-Blocking UI):** Use `rayon`, dedicated `std::thread` workers, `crossbeam-channel`, and `Arc<AtomicBool>` cooperative cancellation. Always run blocking `crossbeam_channel::Receiver::recv()` loops and `rfd::FileDialog` calls on `cx.background_executor()`, never on the GPUI foreground thread.
- **Deterministic Subpaths & Option B Handoff:** `relative_subpath` is strictly `file_path.strip_prefix(picked_or_dropped_root_dir)` for folders (`None` for individual files). Manual edits on a preset snapshot the active preset's truth-table values before switching to `CompressionPreset::Custom`.
- **License-Safe Crate Matrix:** MIT / Apache-2.0 / Unlicense only; zero GPL/AGPL/LGPL crates (`imagequant`, `zenquant`, `zenwebp`, etc. are forbidden).

## 4. Handoff Notes for Next Brief (`Brief #04`)
- **State & CTA Contracts (`squozi-core`):** `OutputMode`, `QueueItemStatus`, `compute_cta_state`, `format_bytes`, and `format_savings_delta` are implemented and unit-tested in `crates/squozi-core/src/state.rs`.
- **Queue & Relative Subpaths (`squozi-app`):** `QueueItem` (`crates/squozi-app/src/ui/queue_pane.rs`) already records `path`, `canonical_path`, `relative_subpath`, `input_format`, `original_bytes`, and `status` ready for `rayon::ThreadPool` batch execution and `Preserve Folder Structure`.
- **CTA & Output Folder Hooks:** Replace the placeholder `on_cta` and `on_open_output_folder` handlers in `crates/squozi-app/src/ui/workspace.rs` with the `rayon` Batch Execution Lane, `.squozi.tmp` atomic writes, collision suffix resolution, and COM `IFileOperation` Recycle Bin protection.
