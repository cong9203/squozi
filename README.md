# Squozi

Offline-first Windows 10/11 desktop image compressor built in pure Rust (`gpui-ce = "=0.3.0"`, DirectX 11) with a 2-Card Clear Optical frosted glass UI, 5-in/3-out imaging pipeline (`JPEG`, `PNG`, `WebP`, `BMP`, `HEIC/HEIF` -> `JPEG`, `PNG`, `WebP`), progressive Live Preview, `rayon` batch engine, COM Recycle Bin overwrite protection, and Velopack auto-updates.

## Prerequisites

- **OS:** Windows 10/11 (`x86_64-pc-windows-msvc`)
- **Rust:** `>= 1.95.0` (Edition 2024)
- **Optional (for Installer packaging):** .NET SDK + Velopack CLI (`dotnet tool install -g vpk`)

## Development & Verification

```powershell
# Format, lint, and run all workspace tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Run in debug mode (retains console logging)
cargo run -p squozi-app

# Run automated 1-second startup smoke test
$env:SQUOZI_SMOKE_EXIT_MS = '1000'; cargo run -p squozi-app
```

## Release Build & Packaging

Build the optimized GUI-subsystem release binary (`target/release/squozi-app.exe` with embedded `squozi.ico` and Windows VersionInfo metadata):

```powershell
cargo build --release -p squozi-app
```

Package both the **Portable ZIP** (`dist/Squozi-<version>-win-x64-portable.zip`, containing `Squozi.exe` and `.portable` at the archive root) and the **Velopack Installer** (`dist/velopack/Squozi-win-Setup.exe`, `.nupkg`, `releases.win.json` when `vpk` is installed):

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1
```

Pass `-SkipBuild` if `target/release/squozi-app.exe` is already built, or `-Version <X.Y.Z>` to override the version read from `Cargo.toml`.

## Local Auto-Update Verification

By default, installed builds check GitHub Releases via `velopack::sources::GithubSource`. To verify update detection offline against a local Velopack release folder (`releases.win.json` + `.nupkg`), set:

```powershell
$env:SQUOZI_UPDATE_FEED_DIR = 'D:\path\to\dist\velopack'
```

## License

Dual-licensed under **MIT OR Apache-2.0**. All workspace dependencies are strictly MIT / Apache-2.0 / Unlicense (zero GPL/AGPL/LGPL crates).
