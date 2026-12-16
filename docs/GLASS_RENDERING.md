# GPU-Native Frosted Glass Architecture (`gpui-ce = "=0.3.0"`, DirectX 11)

## 1. Design Goal & Performance Budget
Deliver restrained Apple-like optical depth with controlled tint, specular top edge, and WCAG AA contrast using **`gpui-ce = "=0.3.0"` GPU primitives** on Windows DirectX 11 while keeping frame times smooth on **Intel Iris Xe (i5-1135G7, 16 GB RAM, Windows 11)** and clean fallback on **Windows 10**.

All glass effects are **strictly internal to the Squozi window** — never use Windows DWM Acrylic/Mica desktop transparency and never draw geometric circles or orbs on Layer 0.

## 2. Three-Layer GPU Pipeline

### Layer 0 — Internal Ambient Canvas (Non-Glass)
- **`CanvasTone` Presets:**
  - **`Subtle`:** Light `#F3F5F8` / Dark `#0F1115`.
  - **`Deep Tinted` (Default):** Light `#E4E8F0` (+ `4%` current-accent wash when `Ambient Tint` is On) / Dark `#090B0F`.
- **`Ambient Tint` Toggle (`ambient_tint_enabled`, default `true`):**
  - When **On**: Squozi renders the analytical elliptical bottom-right Accent Glow `(0.88W, 0.96H)` radii `(0.78W, 0.75H)` (4-stop smooth falloff, locked `glow_intensity = 0.35`) and subtle top-left counter-diffusion `(0.14W, 0.12H)` radii `(0.58W, 0.54H)` into a tiny cached `164×104` BGRA `RenderImage` (`160×100` logical canvas + `2px` edge-clamped border on all 4 sides, painted via `window.paint_image` so DirectX bilinear sampling never bleeds transparent-black atlas padding).
  - When **Off**: Layer 0 renders the pure base `CanvasTone` color (`Subtle` or `Deep Tinted`) with **zero** elliptical ambient accent glow and **zero** accent wash (still strictly internal to the window).
- Layer 0 only rebuilds when `(ResolvedTheme, AccentColor, CanvasTone, glow_intensity, ambient_tint_enabled)` changes — zero CPU blur and zero resize rebuilds.

### Layer 1 — Raised Luminous Glass Slab Stack & Locked `SurfaceStyle` Presets (`GlassCard`, `12px` Squircle Corners)
- Single source of truth in `squozi_core::SurfaceStyle::glass_params()`:

| `SurfaceStyle` | `glass_opacity` | `specular_rim` | `glow_intensity` | `shadow_lift` | `blur_sigma` | `uses_blur` |
|---|---|---|---|---|---|---|
| **`Transparent`** | `0.15` (15%) | `0.20` (20%) | `0.35` (35%) | `0.70` (70%) | `48.0` (48px) | `true` |
| **`Frosted` (Default)** | `0.50` (50%) | `0.20` (20%) | `0.35` (35%) | `0.70` (70%) | `48.0` (48px) | `true` |
| **`Solid`** | Solid `glass-fallback-bg` | `0.10` (10%) | `0.35` (35%) | `1.20` (120%) | `0.0` (0px) | `false` |

- Both Card 1 (Unified Queue + Preview) and Card 2 (Controls) use GPU-native `gpui-ce` primitives (`crates/squozi-app/src/ui/glass_card.rs`):
  1. **Dual Outset `BoxShadow` Casters:**
     - **Wide Lift:** `offset (0, 10px)`, `blur 28px`, `rgba(15,23,42,0.08)` Light / `rgba(0,0,0,0.46)` Dark, scaled by `shadow_lift` (`0.70` glass, `1.20` solid).
     - **Tight Contact:** `offset (0, 1px)`, `blur 4px`, `spread 1px`, `rgba(15,23,42,0.08)` Light / `rgba(0,0,0,0.36)` Dark, scaled by `shadow_lift`.
  2. **Clipped `12px` Squircle Card Body (`.rounded(px(12.)).rounded_smoothing(0.6)` + `.overflow_hidden()`):**
     - When `effective_glass == true` (`Transparent` or `Frosted` with OS Transparency enabled): renders an aligned Layer 0 backdrop replica under the card (compensating for outset shadow interior tinting), topped by `.backdrop_blur(px(48.0))` + vertical frosted sheen (`linear_gradient(180deg, ...)` scaled by `glass_opacity / 0.72`) + card children.
     - When `!effective_glass` (`Solid` preset or OS Transparency disabled): resolves 1:1 to `SurfaceStyle::Solid.glass_params()` (`glass-fallback-bg`, `0px` blur, `10%` specular rim, `120%` shadow lift) with zero layout shift.
  3. **Top-Lit Inner Specular Sheen:** `.inset()` `BoxShadow` (`offset (0, 1.5px)`, `blur 2px`, scaled by `specular_rim`: `20%` for glass, `10%` for `Solid`/fallback).
  4. **Topmost Continuous Rim Overlay (Zero Hitbox):** Unbroken `12px` squircle overlay with `.border(px(1.5))` `glass-rim` in glass mode, or `1px` `border-hairline` in `Solid`/fallback mode.

### Layer 2 — Dynamic Floating Pills (Preview Viewport Only)
- Small floating overlays (`Split / Orig / Comp`, zoom `- / % / + / Fit`, `Compare`, top `Original` / `Compressed` badges) apply GPU `.backdrop_blur(px(blur_sigma.min(24.0)))` (`24px` in glass modes, `0px` in `Solid`/fallback) over `rgba(255,255,255,0.34)` Light / `rgba(20,22,28,0.38)` Dark + `1px` `pill-border` + inset top specular edge + elevation shadow so they sample the live zoomed/panned preview image.

## 3. Windows 10 & Transparency Fallback Matrix
Backdrop fallback changes ONLY the card/pill material (resolving 1:1 to `SurfaceStyle::Solid`); layout, spacing, and typography never shift.

| `SurfaceStyle` | OS Environment | Effective Material | Status Label |
|---|---|---|---|
| `Transparent` / `Frosted` | Win 11 + `EnableTransparency == 1` | Full Hybrid Glass (`48px` card blur, `24px` pill blur) | `Active (Windows 11 Hybrid Glass)` |
| `Transparent` / `Frosted` | Win 11 + `EnableTransparency == 0` | 1:1 `Solid` fallback (`glass-fallback-bg`, `0px` blur, `10%` rim, `120%` lift) | `Backdrop Fallback (Windows Transparency Effects disabled)` |
| `Transparent` / `Frosted` | Windows 10 + `EnableTransparency == 1` | Verified compatible GPU `backdrop_blur` cards + pills | `Active (Windows 10 Compatible Backdrop)` |
| `Transparent` / `Frosted` | Windows 10 + `EnableTransparency == 0` | 1:1 `Solid` fallback (`glass-fallback-bg`, `0px` blur, `10%` rim, `120%` lift) | `Backdrop Fallback (Windows Transparency Effects disabled)` |
| `Solid` | Any | Opaque `Solid` surface (`glass-fallback-bg`, `0px` blur, `10%` rim, `120%` lift) | `Solid Surface (Disabled by app setting)` |
