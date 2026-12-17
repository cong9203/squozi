# AGENTS.md — Squozi (Pure-Rust `gpui-ce = "=0.3.0"`)

Squozi is an offline-first Windows 10/11 desktop image compressor built with **Rust (`x86_64-pc-windows-msvc`, MSRV >= 1.95.0)** and **`gpui-ce = "=0.3.0"` + `gpui_ce_platform = "=0.3.0"`** (`Apache-2.0`, DirectX 11 Windows backend).

Read the relevant file in `docs/` before modifying any subsystem:
- `docs/ARCHITECTURE.md` — Workspace layout, 3-lane concurrency (no Tokio), state machines, Velopack portable storage.
- `docs/IMAGING_AND_LICENSING.md` — 5-in/3-out pipeline, Option 2 presets, EXIF/ICC/GPS rules, license constraints.
- `docs/DESIGN_SYSTEM.md` — 2-Card Clear Optical layout, tokens, 7 WCAG AA accents, typography, control specs.
- `docs/GPUI_UI_GUIDE.md` — Verified `gpui-ce = "=0.3.0"` idioms, fonts/Phosphor SVGs, `WindowControlArea`, `ExternalPaths`, `actions!`, `uniform_list`.
- `docs/GLASS_RENDERING.md` — GPU-native Raised Luminous Frosted Glass architecture, Layer 0 internal ambient tint, fallbacks, Intel Iris Xe budget.

## 0. Mandatory Progress Tracking (Pre/Post-Task Gate)
- **Pre-Task Gate (Mandatory):** Before running `/plan`, writing code, or proposing changes, ALWAYS read `PROGRESS.md` first to align with completed milestones, locked invariants, and handoff notes. Never redo or regress completed work.
- **Post-Task Gate (Mandatory):** Before finishing any Brief or code change (prior to final Check Gate report), ALWAYS update `PROGRESS.md` (Current Snapshot, Milestone Tracker row, any new Locked Invariants, and Handoff Notes for the next Brief). Keep entries concise and factual—do not turn `PROGRESS.md` into a verbose changelog.

## 1. Non-Negotiable Architecture Rules
- **Strict Layer Separation:** `crates/squozi-core` MUST remain pure Rust with **zero** dependencies on `gpui`, `gpui_platform`, or Win32 GUI APIs. All business logic, presets, state machines, settings persistence, file safety, and imaging live in `squozi-core`.
- **No `tokio`:** Do NOT add `tokio` or async runtimes. Use `rayon`, dedicated `std::thread` workers, `crossbeam-channel`, and `Arc<AtomicBool>` cooperative cancellation.
- **Startup Order:** `VelopackApp::build().run()` MUST execute as the very first call in `main()` before `gpui_platform::application()` or DirectX initialization.

## 2. Dependency & License Guardrails (MIT / Apache-2.0 Only)
- **Zero GPL / AGPL / LGPL Crates:** NEVER add `imagequant`, `zenquant`, `zenwebp`, GPL/AGPL HEIC crates, or LGPL dynamic decoders. Check `Cargo.lock` licenses before introducing any new dependency.
- **Version Pins (Do Not Loosen Without Approval):**
  - `gpui-ce = "=0.3.0"` and `gpui_ce_platform = "=0.3.0"` (`Apache-2.0`)
  - `windows-registry = "0.101.0"` and `windows-version = "0.101.0"` (plus `windows = "=0.101.0"` only when COM `IFileOperation` / `ShellExecuteW` is needed in later briefs)
  - `mozjpeg-rs = "=0.9.2"` (pre-1.0 API, when imaging arrives)
- **Dynamic Metadata Only:** Never hardcode app version or library versions in UI strings; read them dynamically from build/runtime metadata.

## 3. UI & Visual Guardrails
- **Custom Optical Controls Only:** Build all controls in pure `gpui-ce` (`crates/squozi-app/src/ui/primitives.rs`) with zero external widget kits.
- **Frosted Glass Scope:** Apply GPU-native `.backdrop_blur(...)` ONLY to the 2 main workspace cards (Card 1: Unified Queue+Preview; Card 2: Compression Controls) and small Preview Floating Pills (clamped `<= 24px`). Keep Layer 0 strictly internal (no Windows DWM Acrylic/Mica desktop transparency, no geometric circles/orbs). NEVER apply glass/blur to buttons, dropdown popups, tooltips, queue items, splitters, `SettingsWindow`, or confirmation modals.
- **Zero Focus Glow:** Focus states MUST use a crisp `1.5px` solid `accent-core` border (`focus_visible`). NEVER add soft blurred focus glows.
- **App Icons:** Use the user-supplied `assets/icons/squozi.ico` and `assets/icons/squozi.png`. Never replace or redesign them.

## 4. Error Handling & File Safety
- **Zero Panics on User Input:** NEVER call `.unwrap()`, `.expect()`, or indexing that can panic on user files, image bytes, EXIF/ICC blobs, paths, or JSON settings. Return typed `thiserror` errors.
- **Atomic Writes Only:** Always write to `<target>.squozi.tmp` in the destination directory, flush, then atomically rename. Always clean up `.squozi.tmp` on error or cancellation.
- **Overwrite Recycle Bin Protection:** In `Overwrite` mode, write the new output first, then move the original file to the Windows Recycle Bin via COM `IFileOperation` (`FOFX_RECYCLEONDELETE` + `IFileOperationProgressSink`). If the OS cannot recycle the file, **abort the overwrite and preserve the original file**. NEVER permanently delete user files.
- **Never Interrupt Active Batch:** Auto-update checks/downloads may run in background, but MUST NEVER restart or terminate the app while a batch compression is running.

## 5. Mandatory `gpui-ce = "=0.3.0"` Verification & Workflow
- **`gpui-ce = "=0.3.0"` Verification Rule:** NEVER assume upstream Zed `gpui` APIs (e.g., legacy `ViewContext`, `WindowContext`, `Model`, or `View` types) from memory. Always verify exact types, traits, and method signatures directly from the local Cargo registry source (`gpui-ce-0.3.0`, `gpui_ce_platform-0.3.0`, `gpui_ce_windows-0.3.0`) and `docs/GPUI_UI_GUIDE.md` before coding.
- **Session Consistency Rule:** Strictly respect task scope (do NOT refactor unrelated modules or introduce speculative abstractions), follow `docs/GPUI_UI_GUIDE.md` idioms consistently across sessions, and NEVER bypass the required check gate:
  1. `cargo fmt --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
- **Scope Discipline:** Do not add out-of-scope v1 features (no resize/crop, no per-file preset overrides, no AVIF/TIFF/GIF, no telemetry/cloud).

## 6. Workspace Disk Usage Management
- **When to Check:** At the end of any task that runs `cargo build`, `cargo test`, or `cargo run` (right before presenting the final summary), run a single lightweight PowerShell command to measure the total size of the project directory and `target/`:
  ```powershell
  $total = (Get-ChildItem -Recurse -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum / 1GB
  $target = if (Test-Path target) { (Get-ChildItem target -Recurse -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum / 1GB } else { 0 }
  "Total: {0:N2} GB | target/: {1:N2} GB" -f $total, $target
  ```
- **10 GB Threshold Prompt:** If the total project size exceeds **10.00 GB**, explicitly report the exact total size and `target/` size to the user and **ask whether they want to clean up**, offering two options:
  - **Light clean:** Remove stale build caches (e.g., `target/debug/incremental` or an unused profile via `cargo clean --release` / `cargo clean --profile dev`) to avoid full `gpui-ce` rebuilds.
  - **Full clean:** Run `cargo clean` to reclaim all of `target/`.
- **Strict Confirmation Rule:** NEVER delete files or run `cargo clean` automatically without explicit user approval in that turn.
## Release Workflow (`v0.1.x+`)

When the Product Owner requests a new release (e.g., `v0.1.1`), follow this exact sequence:

1. **Version Bump & Notes:**
   - Bump `version` in root `Cargo.toml` and update `PROGRESS.md`.
2. **Pre-Release Check Gate:**
   - Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo tree -p squozi-core` (must remain 0 forbidden deps).
3. **Build & Package:**
   - Run `powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1`.
   - Verify all 5 release artifacts exist:
     - `dist/velopack/Squozi-win-<version>-Setup.exe`
     - `dist/velopack/Squozi-<version>-full.nupkg`
     - `dist/velopack/releases.win.json`
     - `dist/Squozi-<version>-win-x64-portable.zip`
     - `dist/SHA256SUMS.txt`
4. **Mandatory Approval Gate (STOP Before Publishing):**
   - Present the Check Gate summary, artifact sizes, and draft Release Notes to the Product Owner.
   - **NEVER** run `git push` or `gh release create` without explicit confirmation.
5. **Tag, Push & Publish (After Approval):**
   - Commit and tag: `git add -A && git commit -m "chore(release): v<version>" && git tag -a v<version> -m "Squozi v<version>"`
   - Push: `git push origin main --tags`
   - Publish via GitHub CLI (`gh`):
     `gh release create v<version> --title "Squozi v<version>" --notes "<approved_notes>" dist/velopack/Squozi-win-<version>-Setup.exe dist/velopack/Squozi-<version>-full.nupkg dist/velopack/releases.win.json dist/Squozi-<version>-win-x64-portable.zip dist/SHA256SUMS.txt`
6. **Disk Check:**
   - Report total workspace and `target/` size per the 10.00 GB policy (never auto-delete).

