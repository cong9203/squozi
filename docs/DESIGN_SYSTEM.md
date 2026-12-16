# Squozi Design System — Clear Optical (2-Card Unified Workspace)

## 1. Layout & Geometry
- **Base Grid:** `4px` (`4, 8, 10, 12, 16, 20, 24`).
- **MainWindow:** Default `1200×760`, minimum `960×640` (zero clipping or overflow at `960×640`).
- **Workspace Framing (Full-Height 2-Card Layout, Brief #01-GPUI.3):** No standalone top titlebar strip. Both Card 1 and Card 2 extend to full window height with `10px` outer inset on all 4 sides (top, right, bottom, left) and a `10px` horizontal gap between Card 1 (`flex: 1`) and Card 2 (`fixed 320px`).
- **Seamless Window Drag Regions (`4A`):** The `10px` top window inset, the `10px × 40px` inter-card gap header strip, Card 1 Tier 1, empty space in Card 1 Tier 2, and Card 2's top bar carry `WindowControlArea::Drag` (drag-to-move, Aero Snap, double-click maximize/restore).
- **Card 1 — Unified Workspace Card (Left, `flex: 1`):**
  - **2-Tier Header (`1B` + `3A`, transparent over glass, single `1px` hairline divider between Tier 1 and Tier 2):**
    - **Tier 1 (`40px`, draggable):** Left `24×24` shadowed `squozi.png` logo (`48×48` Lanczos3 source) + uniform `Squozi - Image Compressor` (`Inter` SemiBold `13.5px`, primary; collapses to `Squozi` when narrow) + `flex-1` drag spacer + right active filename & `Inter` `tnum` size delta aligned pixel-for-pixel (`12px` / `16px` line-height, `items_center()`).
    - **Tier 2 (`38px`, no divider below):** Left single macOS-style `Sidebar` toggle (`SidebarSimple`, Option 2) + `[Card | Compact]` view-mode segmented switcher + icon-only `[Clear / Restore]` button (Queue-only controls hide when Queue is collapsed) + `flex-1` drag spacer + right `[+ Add Files]` & `[+ Add Folder]` `ButtonKind::Glass` buttons (collapsing to `+ Files` / `+ Folder` when narrow).
  - Empty State: Full-card drop zone (`ExternalPaths`) with `+ Add Files` and `+ Add Folder`.
  - Populated State: Frameless `Queue` (`default 276px`, resizable `228px–400px`, sitting directly on Card 1's glass surface with `58px`/`35px` rows, subtle inset horizontal item dividers, and a flat `40px` bottom footer (`2B`) with item count on the left and `ButtonKind::Glass` `Output` button on the right) + internal non-glass splitter (`8px` hit target, invisible at rest, `2px` accent pill on hover/drag; double-click toggles Preview visibility for full-width Queue) + Framed `Preview` (`flex: 1`, `10px`-radius inner stage card with `Original`/`Compressed` floating pills, topmost `1px` hairline border overlay, and `Fit` default zoom). `Ctrl+1` / `Ctrl+2` shortcuts remain active with the collapse guard preventing both panes from collapsing simultaneously.
  - Both main glass cards use `gpui-ce` GPU primitives (`12px` `.rounded_smoothing(0.6)` squircle corners, dual outset `BoxShadow` wide-lift + tight-contact casters, GPU `.backdrop_blur(...)` over Layer 0 + vertical sheen gradient, inset top-lit specular `BoxShadow`, and topmost continuous rim overlay) with zero layout shift across `Transparent` / `Frosted` / `Solid`.
- **Card 2 — Controls Card (Right, fixed `320px`):**
  - **Titleless `40px` Top Bar (`4A`, single `1px` hairline divider beneath):** No title text or header icon. Left: concentric top-left `[Settings]` `ButtonKind::Glass` gear icon button (`1B`: `6px` top/left inset, `28×28`, `6px` squircle radius so `inset + radius == 12px`). Middle: `flex-1` `WindowControlArea::Drag` spacer. Right: `[Min]` `[Max/Restore]` `[Close]` (`40px` wide each, bound strictly to `WindowControlArea::{Min, Max, Close}` with zero `.on_click`; `Close` matches Card 2's top-right `12px` squircle on red hover).
  - Scrollable body + pinned CTA footer (`~86px`), zero additional internal dividers.
- **SettingsWindow (Non-Modal, 100% Opaque, 0 Glass):** Default `780×540`, min `680×480`. Left sidebar `196px` (6 sections: `General`, `Appearance`, `Defaults`, `Output & Safety`, `Performance`, `About`) + content area (`24px` padding, `520px` max content width).
- **Corner Radii:** Main Glass Cards `12px` · Inner Preview Stage / Queue Card Items / Modals / Popups `10px` · Controls / Segmented / Floating Bar `8px` · Badges `6px`.

## 2. Color Tokens (WCAG AA >= 4.5:1)

### Surfaces, Text & Borders
| Token | Light Theme | Dark Theme | Usage |
|---|---|---|---|
| `canvas-bg` | `Subtle`: `#F3F5F8` / `Deep Tinted`: `#E4E8F0` (+4% accent wash when `Ambient Tint` is On) | `Subtle`: `#0F1115` / `Deep Tinted`: `#090B0F` | Layer 0 window canvas (`CanvasTone` + `Ambient Tint` toggle) |
| `glass-tint-top / bottom` | Scaled from `0.80 -> 0.62` (`Transparent`: `15%`, `Frosted`: `50%`) | Scaled from `0.66 -> 0.56` (`Transparent`: `15%`, `Frosted`: `50%`) | Vertical sheen gradient on Card 1 & Card 2 (`SurfaceStyle::{Transparent, Frosted}`) |
| `glass-fallback-bg` | `#FFFFFF` | `#181B22` | Card surface in `Solid` mode or when OS Transparency is disabled (`10%` specular rim, `120%` shadow lift) |
| `surface-opaque` | `#FFFFFF` | `#1C2028` | SettingsWindow, modals, dropdown popups, tooltips |
| `surface-control` | `#FFFFFF` | `#232833` | Closed dropdowns, text inputs, secondary buttons |
| `surface-subtle` | `#EEF1F6` | `#14171E` | Segmented tracks, Settings sidebar, subtle hover |
| `preview-stage-bg` | `#E6E9EE` | `#0B0D11` | Neutral image viewport backdrop |
| `checkerboard-a / b` | `#E5E7EB` / `#F3F4F6` | `#232730` / `#1B1F27` | Alpha checkerboard inside image bounds only |
| `text-primary` | `#111827` | `#F3F4F6` | Headings, filenames, primary labels |
| `text-secondary` | `#4B5563` | `#A1A9B8` | Section captions, original sizes |
| `text-muted` | `#5C6675` | `#828B9C` | Placeholders, disabled text, secondary metadata |
| `border-hairline` | `rgba(15,23,42,0.08)` | `rgba(255,255,255,0.08)` | Internal splitter, dividers, fallback card border |
| `glass-rim` | `rgba(255,255,255,0.92)` | `rgba(255,255,255,0.16)` | Topmost `1.5px` luminous glass rim on Card 1 & Card 2 (`GlassParams::specular_rim`) |
| `pill-border` | `rgba(255,255,255,0.75)` | `rgba(255,255,255,0.16)` | Layer 3 Preview Floating Pill rim (`border-hairline` in fallback) |
| `border-control` | `rgba(15,23,42,0.14)` | `rgba(255,255,255,0.14)` | Input/button outlines |

### 7 Accent Colors (Separated `accent-core` vs WCAG AA `cta-fill`)
| Accent | `accent-core` | Light CTA Fill (`on-accent`) | Dark CTA Fill (`on-accent`) | Soft Tint |
|---|---|---|---|---|
| **Teal (Default)** | `#05ABA3` | `#047E78` (`#FFFFFF`) | `#05ABA3` (`#041B1A`) | `rgba(5,171,163,0.12)` |
| **Ocean Blue** | `#3B82F6` | `#2563EB` (`#FFFFFF`) | `#5B9BF8` (`#07152B`) | `rgba(59,130,246,0.12)` |
| **Indigo** | `#6366F1` | `#4F46E5` (`#FFFFFF`) | `#818CF8` (`#0E1033`) | `rgba(99,102,241,0.12)` |
| **Emerald** | `#10B981` | `#057A55` (`#FFFFFF`) | `#10B981` (`#041F16`) | `rgba(16,185,129,0.12)` |
| **Coral** | `#EF6457` | `#C94032` (`#FFFFFF`) | `#F27163` (`#290B08`) | `rgba(239,100,87,0.12)` |
| **Graphite** | `#64748B` | `#374151` (`#FFFFFF`) | `#E5E7EB` (`#111827`) | `rgba(100,116,139,0.14)` |
| **Amber** | `#F59E0B` | `#B45309` (`#FFFFFF`) | `#F59E0B` (`#241403`) | `rgba(245,158,11,0.14)` |

### Semantic Status Colors
- **Saved / Done:** Light `#047857` (pill `rgba(4,120,87,0.10)`) · Dark `#34D399` (pill `rgba(52,211,153,0.14)`).
- **Optimized:** Light `#0369A1` · Dark `#38BDF8`.
- **Warning / Cancelled / Overwrite:** Light `#B45309` · Dark `#FBBF24`.
- **Error / Destructive:** Light `#DC2626` · Dark `#F87171`.

## 3. Typography & Iconography
Embed static TTF files (`SIL OFL 1.1`) via `include_bytes!` and `cx.text_system().add_fonts(...)`:
- `Inter-Regular.ttf` (`400`), `Inter-Medium.ttf` (`500`), `Inter-SemiBold.ttf` (`600`), `Inter-Bold.ttf` (`700`) — all UI headings, controls, body copy, and tabular numeric readouts (with OpenType `tnum` enabled via `gpui::FontFeatures`).

| Role | Family & Weight | Size / Line-Height | Usage |
|---|---|---|---|
| `display-empty` | Inter `600` | `17px` / `24px` | Empty State title |
| `title-section` | Inter `600` | `15px` / `20px` | Settings page headers & modal titles |
| `title-card` | Inter `600` | `13.5px` / `18px` | `Queue`, `Preview`, `Compression` headers |
| `body-control` | Inter `500` | `13px` / `18px` | Buttons, dropdowns, filenames, control labels |
| `body-regular` | Inter `400` | `12.5px` / `18px` | Descriptions, hints, modal body |
| `data-tabular` | Inter `500` (`tnum`) | `12px` / `16px` | Sizes, `%` deltas, counters, quality/zoom readouts |
| `badge-micro` | Inter `600` (`tnum`) | `10.5px` / `14px` | `HEIC → JPEG`, `BMP → PNG`, `ORIGINAL` |

- **Icons:** Phosphor Icons (`MIT`), `Bold` weight for crisp `16px` action/pill icons and `18px` card header icons, plus `Fill` weight for active panel/status indicators. Rendered from embedded bytes and tinted via `gpui::svg().data(...)` + `.text_color(...)`.

## 4. Control & Interaction Standards
- **Zero Focus Glow:** Crisp `1.5px` `accent-core` border on keyboard focus.
- **Queue Rows:** Card View `64px` (`44×44` thumb, `6px` radius) vs Compact View `38px` (`24×24` thumb). Active row uses `accent-soft-tint` + subtle `1px` `rgba(accent-core, 0.24)` hairline border + `2.5px` left `accent-core` indicator bar; unselected rows stay completely transparent over the glass surface.
- **Preview Viewport:** Split View divider (`1.5px` visible line, `18px` drag hit area, `28px` center handle) takes pointer priority over Pan. Top corner badges fade to `opacity: 0.72` when pointer leaves viewport.
- **Modals:** Dark backdrop `rgba(0,0,0,0.42)`, `420px` opaque dialog, `12px` radius. Overwrite modal focuses `Cancel` by default; `Enter` must never trigger confirmation.
