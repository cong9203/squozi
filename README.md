<div align="center">
  <img src="assets/icons/squozi.png" alt="Squozi Logo" width="96" height="96" />
  <h1>Squozi</h1>
  <p><strong>Offline-first, fast, and polished desktop image compressor for Windows 10/11.</strong></p>

  <p>
    <a href="https://github.com/cong9203/squozi/releases/latest"><img src="https://img.shields.io/github/v/release/cong9203/squozi?style=plastic&color=0D9488" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20(x64)-0078D6?style=plastic&logo=windows" alt="Platform Windows" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20GPUI-DEA584?style=plastic&logo=rust" alt="Rust + GPUI" />
    <img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue?style=plastic" alt="License" />
  </p>

  <p>
    <a href="https://github.com/cong9203/squozi/releases/latest"><strong>Download Latest Release</strong></a>
    ·
    <a href="#features">Features</a>
    ·
    <a href="#supported-formats">Formats</a>
    ·
    <a href="#build-from-source">Build from Source</a>
  </p>
</div>

<br />

<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hero-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.png" />
    <img src="docs/screenshots/hero-light.png" alt="Squozi Main Workspace" width="100%" />
  </picture>
</div>

---

## Why Squozi?

Most image compressors are either slow web tools with upload limits, clunky legacy utilities, or heavy Electron apps. **Squozi** is written in native **Rust** with a GPU-accelerated **GPUI** interface — giving you instant local compression, real-time visual comparison, and non-destructive file safety with zero cloud uploads.

## Features

- **5-in / 3-out Native Imaging Pipeline** — Decode **JPEG, PNG, WebP, BMP, and HEIC/HEIF**; output optimized **JPEG** (MozJPEG), **PNG** (lossless `oxipng` or lossy `quantizr`), and **WebP**.
- **Two-Stage Progressive Live Preview** — Instantly displays the original image and streams the exact full-resolution compressed byte count and `%` savings delta as you tweak settings.
- **Interactive Visual Comparison** — Compare **Split**, **Original**, **Compressed**, or **Hold-to-Compare (`Space`)** with smooth zoom, pan, and an alpha transparency checkerboard.
- **Multi-Threaded Batch Engine** — Bounded `rayon` worker pool with real-time per-item progress, instant cooperative cancellation, and automatic `Already Optimized` detection.
- **Non-Destructive File Safety** — Every output is written atomically via `.squozi.tmp` (zero corrupted/partial files), resolves filename collisions cleanly (`name (1).ext`), and moves originals to the **Windows Recycle Bin** via COM `IFileOperation` in Overwrite mode.
- **Native Windows Glass UI** — Choose between **Frosted**, **Transparent**, and **Solid** surfaces across **Light / Dark / System** themes and **7 WCAG AA accent colors**.
- **Installed & Portable Ready** — Auto-updates via Velopack in installed builds, or drop a `.portable` marker file beside `Squozi.exe` to keep `settings.json` completely self-contained.

---

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/hero-light.png" alt="Squozi Main Workspace — Light Mode" />
      <p align="center"><sub>Main Workspace (Light) — Frosted glass UI & real-time Split preview</sub></p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/hero-dark.png" alt="Squozi Main Workspace — Dark Mode" />
      <p align="center"><sub>Main Workspace (Dark) — Deep tinted canvas & live byte delta</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/settings-light.png" alt="Squozi Settings — Light Mode" />
      <p align="center"><sub>Settings (Light) — Live-applied themes, 7 accent colors & glass presets</sub></p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/settings-dark.png" alt="Squozi Settings — Dark Mode" />
      <p align="center"><sub>Settings (Dark) — Opaque control center, worker tuning & safe defaults</sub></p>
    </td>
  </tr>
</table>

---

## Supported Formats

| Format | Input | Output | Encoder / Pipeline |
| :--- | :---: | :---: | :--- |
| **JPEG** (`.jpg`, `.jpeg`) | Yes | Yes | `zune-jpeg` decode · **MozJPEG** encode (Quality, Progressive, 4:2:0 / 4:4:4, Alpha matte) |
| **PNG** (`.png`) | Yes | Yes | Lossless **oxipng** (Fast / Balanced / Max) · Lossy **quantizr** (Quality + Dithering) |
| **WebP** (`.webp`) | Yes | Yes | Static **libwebp** (Lossy Quality + Effort, or Exact Lossless) |
| **HEIC / HEIF** (`.heic`, `.heif`) | Yes | Convert | Pure-Rust `heifer` decode · Configurable fallback (default `HEIC → JPEG`) |
| **BMP** (`.bmp`) | Yes | Convert | Configurable fallback (default `BMP → PNG`) |

**Metadata Controls:** Choose between **Strip GPS** (default — keeps EXIF camera info & orientation, strips location), **Strip All**, or **Keep All**.

---

## Save Modes & Safety

- **Subfolder** *(default)* — Saves outputs into a subfolder (default `Squozi`) next to the source files.
- **Suffix** — Saves alongside originals with a custom suffix (default `-squozi`). Skips writing if the file is already optimized.
- **Custom Folder** — Exports to a chosen directory with optional **Preserve Folder Structure**.
- **Overwrite (Recycle Bin Protected)** — Requires explicit mouse confirmation (`Enter` is intentionally blocked). Moves each original file to the **Windows Recycle Bin** via `IFileOperation` before replacing; if recycling fails, the overwrite is aborted and your original file remains untouched.

---

## Download & Installation

Grab the latest build from [**GitHub Releases**](https://github.com/cong9203/squozi/releases/latest):

| Package | File | Notes |
| :--- | :--- | :--- |
| **Installer (Recommended)** | `Squozi-win-<version>-Setup.exe` | Installs per-user with Start Menu shortcut and automatic Velopack updates. |
| **Portable (No Install)** | `Squozi-<version>-win-x64-portable.zip` | Unzip and run `Squozi.exe`. Includes `.portable` marker so `settings.json` stays beside the executable. |

**System Requirements:** Windows 10 or Windows 11 (64-bit x64) with DirectX 11–capable GPU.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Space` (Hold) | Temporarily view the uncompressed **Original** image |
| `ArrowUp` / `ArrowDown` | Navigate through the image queue |
| `Ctrl + 1` / `Ctrl + 2` | Switch queue / workspace view modes |
| `Escape` | Close confirmation modal |

---

## Architecture

Squozi uses a strict **2-crate workspace** and a **3-lane concurrency model** (zero `tokio` overhead):

```text
squozi/
├── crates/
│   ├── squozi-core/   # 100% pure-Rust imaging engine, presets, metadata, atomic batch & settings
│   └── squozi-app/    # Native GPUI-CE Windows UI, ingestion/preview/batch workers, COM & Velopack
├── assets/            # App icons, Phosphor SVGs, Geist & Inter fonts
└── scripts/           # Windows release & Velopack packaging scripts
```

- **Lane 1 (UI Thread):** 60+ FPS GPUI-CE rendering with zero blocking I/O.
- **Lane 2 (Ingestion & Live Preview Workers):** Background `std::thread` pipelines with `walkdir`, magic-byte validation, `fast_image_resize` thumbnails, and a `<= 3`-entry `Arc<DecodedImage>` LRU cache.
- **Lane 3 (Batch Engine):** Dedicated `rayon::ThreadPool` (`clamp(logical_cpus / 2, 2, 4)` by default, configurable in Settings).

---

## Build from Source

### Prerequisites
- **Windows 10/11 (x64)** with MSVC Build Tools (`x86_64-pc-windows-msvc`)
- **Rust** `>= 1.95.0`
- *(Optional, for Installer packaging)* Velopack CLI: `dotnet tool install -g vpk`

### Run & Test
```powershell
# Run in dev mode (third-party imaging crates compile at opt-level = 2)
cargo run -p squozi-app

# Run full test suite & lint checks
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Package a Release
```powershell
# Builds --release, creates Portable ZIP and Velopack Installer in dist/
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1
```

---

## License

Dual-licensed under **MIT** or **Apache-2.0** at your option. All runtime dependencies are strictly permissive (MIT / Apache-2.0 / BSD / Zlib).
