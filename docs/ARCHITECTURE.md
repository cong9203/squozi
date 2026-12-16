# Squozi Architecture

## 1. Cargo Workspace Structure
2-crate Cargo workspace (`resolver = "2"`, target `x86_64-pc-windows-msvc`, Rust `>= 1.95.0`):

```text
squozi/
├── Cargo.toml
├── AGENTS.md
├── assets/
│   ├── fonts/               # Inter-*.ttf (400/500/600/700)
│   └── icons/               # squozi.ico, squozi.png, phosphor/*.svg (Bold & Fill)
├── crates/
│   ├── squozi-core/         # Pure Rust: domain, presets, state machines, settings, imaging, file safety
│   └── squozi-app/          # Windows binary: gpui-ce 0.3.0 UI, GPU frosted glass, worker bridge, Velopack
└── docs/
```

## 2. Three-Lane Concurrency Model (No `tokio`)
Squozi is CPU-bound and offline-first. GPUI's foreground UI thread must never be blocked.

1. **UI Thread (`gpui_platform::application()` DirectX Event Loop):** Owns `WorkspaceView` and optional `SettingsWindow` (`Entity<T>` / `WeakEntity<T>` handles). Background tasks marshal state deltas back via `cx.spawn` / `AsyncApp::update` (and `gpui-ce` background executor or `std::thread` + `crossbeam-channel`).
2. **Dedicated Single-Thread Workers (`std::thread` + `crossbeam-channel`):**
   - **Live Preview Lane:** Single cancel-and-replace worker. Debounces slider/text edits by `~150ms`; responds immediately on image selection, preset click, or toggle change. Uses a per-request `Arc<AtomicBool>` stop flag. Maintains a bounded RAM cache (`<= 3` decoded full-res source images with `Arc` ref-counting so `Clear Cache` never interrupts in-flight work or resurrects stale previews). Always compresses at full original resolution for 100% accurate output size, while clamping display textures to `<= 2560px` on the long edge.
   - **Ingestion & Thumbnail Lane:** Recursively scans dropped/added folders (`walkdir`), filters supported extensions, deduplicates canonical paths, preserves relative subpaths, and decodes EXIF-oriented thumbnails (`<= 96px`) in the background.
3. **Dedicated Batch Pool (`rayon::ThreadPool`):**
   - Worker count: default `clamp(logical_cpus / 2, 2, 4)`, configurable in Settings up to `min(logical_cpus, 8)`.
   - Shared `Arc<AtomicBool>` batch cancellation token checked between pipeline stages and passed into `mozjpeg-rs` stop-aware encoders (`*_with_stop`).
   - Separate from the Preview/Thumbnail lanes so heavy batches never starve UI responsiveness.

## 3. Core State Machines (`squozi-core`)

### 3.1 Queue Item Status
`Pending` | `Compressing` | `Done` | `Optimized` | `Error(String)` | `Cancelled`

### 3.2 Primary CTA Lifecycle
- Queue empty -> `Compress` (disabled)
- Items pending, not yet run -> `Compress (N)`
- Batch running -> controls locked, progress bar + `done / total` counter + immediate `Cancel` button
- All items finished, settings unchanged -> `Compressed (N)` (disabled)
- New files added OR `Cancelled` items remain -> `Compress New (N)` (excludes permanent `Error` items)
- Any compression, format, metadata, or output setting modified -> `Re-compress All (Total)` (includes `Error` items)

### 3.3 Settings Scoping Rules
- **Live-applied across `MainWindow` & `SettingsWindow`:** Theme, Accent Color, Frosted Glass Effect, Input-Only Format Fallbacks (`HEIC/HEIF ->`, `BMP ->`), `Preserve Folder Structure`, `Parallel Workers` (for next batch), `Auto-check for updates`.
- **New-session defaults only (Option 1 — NEVER overwritten by workspace edits):** `Default Queue View`, `Default Preset`, `Default Output Format`, `Default Metadata`, `Default Save Mode`, `Default Subfolder Name`, `Default Filename Suffix`, `Default Custom Folder`.

## 4. Output Modes, Collision Safety & Already Optimized
- **Modes:** `Subfolder` (default `"Squozi"`), `Suffix` (default `"-squozi"`), `Custom Folder` (with `Preserve Folder Structure` default On), `Overwrite`.
- **Thread-Safe Collision Resolution:** Reserve destination paths atomically across worker threads; append ` (1)`, ` (2)`, ... (e.g., `IMG_001 (1).jpg`) instead of overwriting unrelated files.
- **Already Optimized (`!is_format_changed && output_len >= input_len`):**
  - `Subfolder` / `Custom Folder`: copy original file bytes verbatim to destination; mark `Optimized`.
  - `Suffix` / `Overwrite`: skip writing larger file; mark `Optimized`.
  - If `is_format_changed == true`: always write converted output and display actual size delta.
- **Overwrite Protection:** Require opaque confirmation modal (`Cancel` default focus; `Enter` does NOT confirm) showing affected file count and extension-change notices (e.g., `photo.heic -> photo.jpg`). Write temp file -> move original to Recycle Bin via COM `IFileOperation` -> rename temp file to target. If Recycle Bin fails, delete temp file and abort overwrite.

## 5. Settings Persistence & Velopack Integration
- **Packaging:** `velopack = "1.2.161"` (MIT), `GitHubSource` reading GitHub Releases.
- **Portable Detection & Storage:**
  - Portable mode activates when `.portable` exists in the app root (next to `Update.exe` and stub `Squozi.exe`, one level above `current\Squozi.exe` in Velopack portable layouts, or beside the exe in dev builds).
  - Portable `settings.json` MUST be stored in the **root folder outside `current\`** so self-updates replacing `current\` never wipe user settings.
  - Installed mode stores settings at `%AppData%\Squozi\settings.json`.
  - All saves use atomic write + rename. Corrupted JSON is backed up to `settings.json.bak` and cleanly reset to defaults.
- **Update Policy:** Background check on startup when enabled in `Settings -> General` (plus manual `Check for Updates` in `About`). Prompt user before applying/restarting; strictly block restart while a batch is active.
