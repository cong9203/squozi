# Imaging Pipeline & Licensing

## 1. Supported Formats & Keep Original Fallbacks
- **Inputs (5):** `JPEG/JPG`, `PNG`, `WebP`, `BMP` (input-only), `HEIC/HEIF` (input-only).
- **Outputs (3):** `JPEG`, `PNG`, `WebP`.
- **Keep Original Fallbacks (Configurable in `Settings -> Defaults`, applied live):**
  - `HEIC/HEIF` -> default `JPEG` (can change to `PNG` or `WebP`).
  - `BMP` -> default `PNG` (can change to `JPEG` or `WebP`).
  - Queue MUST render explicit conversion badges (`HEIC → JPEG`, `BMP → PNG`).

## 2. Approved Crate Stack & License Matrix (Project: MIT / Apache-2.0)

| Responsibility | Crate & Pin | License | Notes |
|---|---|---|---|
| JPEG Encode | `mozjpeg-rs = "=0.9.2"` | BSD-3-Clause | Pure Rust, `#![forbid(unsafe_code)]`, Trellis + Progressive + `*_with_stop` cancellation |
| JPEG Decode | `zune-jpeg = "0.5.15"` | MIT / Apache-2.0 / Zlib | Handles CMYK, Grayscale, AVX2/SSE |
| PNG Lossless | `oxipng = "10.2.1"` | MIT | `default-features = false` (no `binary`, no `zopfli`, no internal `parallel`); preserves `iCCP` |
| PNG Lossy | `quantizr = "1.4.0"` | MIT | 8-bit palette quantization + dithering (replaces GPL `imagequant`) |
| WebP | `webp = "0.3.1"` | MIT / Apache-2.0 (`libwebp-sys` BSD-3-Clause) | Static MSVC compile; use `encode_advanced(&WebPConfig)` with `exact = 1` for lossless |
| HEIC/HEIF Decode | `heifer = "1.2.0"` | MIT / Apache-2.0 | Pure Rust, zero Microsoft Store codec requirement; verify EXIF/ICC/orientation coverage |
| BMP & PNG Decode | `image = "0.25.10"` | MIT / Apache-2.0 | `default-features = false`, features = `["png", "bmp"]` |
| Resize (Preview/Thumb) | `fast_image_resize = "6.2.0"` | MIT / Apache-2.0 | Alpha-premultiplied AVX2/SSE resize for `<= 96px` thumbs & `<= 2560px` preview textures |
| Metadata I/O | `img-parts = "0.4.2"` + `kamadak-exif = "0.6.2"` | MIT / Apache-2.0 / BSD-2-Clause | Unified ICC/EXIF container read/write + custom pure-Rust TIFF IFD GPS stripper |
| UI Framework | `gpui-ce = "=0.3.0"` + `gpui_ce_platform = "=0.3.0"` | Apache-2.0 | Pure-Rust DirectX 11 Windows UI shell; zero Royalty-Free widget/badge requirements |
| Windows Interop | `windows-registry = "0.101.0"`, `windows-version = "0.101.0"` (+ `windows = "=0.101.0"` for COM Recycle Bin / Shell in Brief #05) | MIT / Apache-2.0 | Registry, OS version, and COM `IFileOperation` |
| Dialogs / Scan / Update | `rfd = "0.17.2"`, `walkdir = "2.5.0"`, `velopack = "1.2.161"` | MIT / Unlicense | Native file/folder pickers, recursive scan, GitHub auto-updater |

**Forbidden Crates:** `imagequant`, `zenquant`, `zenwebp`, `heic` (Imazen AGPL), `libheif-rs` (LGPL DLL complexity).

## 3. Compression Presets Truth Table (Option 2 — Single Source of Truth)
Dynamic visibility follows **Option B**:
- `Output Format == Keep Original` + quick preset (`Quality`/`Balanced`/`Smallest`): hide all codec parameters. Selecting `Custom` reveals 3 sub-tabs (`JPEG | PNG | WebP`).
- `Output Format != Keep Original`: always show that format's parameters (hide 3 sub-tabs). Clicking a preset syncs all sliders/toggles; manual edit switches Preset to `Custom`.

### JPEG (MozJPEG)
- **Quality:** `Q = 90`, `Progressive = On`, `Chroma = 4:4:4`
- **Balanced (Default):** `Q = 82`, `Progressive = On`, `Chroma = 4:2:0`
- **Smallest:** `Q = 68`, `Progressive = On`, `Chroma = 4:2:0`
- **Custom:** `Quality` (1–100), `Progressive` (On/Off), `Chroma Subsampling` (`4:2:0` / `4:4:4`), `Transparent Background` (`White #FFFFFF` default / `Black #000000` / `Custom #RRGGBB`).

### PNG (Lossless for Quality & Balanced)
- **Quality:** Lossless (`oxipng` Balanced, equivalent to `-o 2` in Batch)
- **Balanced (Default):** Lossless (`oxipng` Max, equivalent to `-o 4` in Batch)
- **Smallest:** Lossy Palette via `quantizr` (`Q = 75`, `Dithering = On / 0.85`)
- **Custom:** `Lossy PNG` Off (default) -> `Effort` (`Fast` skip oxipng / `Balanced` / `Max`); On -> `Quality` (1–100) + `Dithering` (On/Off).
- **Live Preview Rule:** Always skip `oxipng` during Live Preview for low latency.

### WebP
- **Quality:** Lossy `Q = 90`, `Effort = Balanced (4)`, `smart_subsample = true`, `alpha_q = 100`
- **Balanced (Default):** Lossy `Q = 80`, `Effort = Balanced (4)`, `smart_subsample = true`, `alpha_q = 90`
- **Smallest:** Lossy `Q = 65`, `Effort = Max (6)`, `smart_subsample = false`, `alpha_q = 80`
- **Custom:** `Lossless` Off (default; sets `exact = 1` when On), `Quality` (1–100 when Lossy), `Effort` (`Fast = 2` / `Balanced = 4` / `Max = 6`).

## 4. Pixel, Color & Metadata Pipeline Requirements
1. **Format Detection:** Sniff magic bytes (never trust file extension alone). Gracefully reject corrupt, truncated, or 0-byte files with clear item `Error` status.
2. **Decode & Normalization:** Handle 16-bit, CMYK, and Grayscale safely into canonical 8-bit sRGB/RGBA buffers while extracting raw `ICC` profile, `EXIF`, and `XMP`.
3. **EXIF Orientation:** Always physically rotate/flip pixels to upright orientation on decode; normalize EXIF tag `Orientation` (`0x0112`) to `1` whenever EXIF is kept.
4. **ICC Color Profile:** Preserve raw ICC profile across **all** output formats and **all three** Metadata modes (`Strip GPS`, `Strip All`, `Keep All`), including after `oxipng`.
5. **Alpha Flattening:** Preserve alpha for PNG/WebP. When encoding JPEG, composite transparent pixels over the configured `Transparent Background` color.
6. **Metadata Modes:**
   - `Strip GPS` (Default): Remove TIFF GPS IFD pointer (`0x8825`) and payload in both Little-Endian (`II`) and Big-Endian (`MM`) EXIF blocks, and strip `exif:GPS*` properties from XMP; retain all other EXIF + ICC.
   - `Strip All`: Remove EXIF, XMP, IPTC; retain ICC.
   - `Keep All`: Retain EXIF (with `Orientation = 1`), XMP, IPTC, and ICC.
