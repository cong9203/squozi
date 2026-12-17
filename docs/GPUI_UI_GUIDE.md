# GPUI-CE (`=0.3.0`) UI Guide for Squozi

Compile-verified idioms used in `crates/squozi-app` on Windows (`x86_64-pc-windows-msvc`, DirectX 11 backend, Rust `>= 1.95.0`). Never assume upstream Zed `gpui` types (`ViewContext`, `WindowContext`, `Model`, `View`) — always follow these verified `gpui-ce = "=0.3.0"` conventions.

## 1. Crate Imports & App Bootstrap
- Depend on both crates (pinned in root `Cargo.toml`):
  - `gpui = { package = "gpui-ce", version = "=0.3.0" }` (`[lib] name = "gpui"`)
  - `gpui_platform = { package = "gpui_ce_platform", version = "=0.3.0" }`
- Startup order in `crates/squozi-app/src/main.rs`:
  1. `velopack::VelopackApp::build().run();` (MUST be first).
  2. `gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(run_app);`
- Core context types in `0.3.0`:
  - `App` (application context in `run_app`), `Window` (window state & input), `Entity<T>` / `WeakEntity<T>`, `Context<T>` (in `Render::render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement`).
  - `cx.listener(|this, event: &E, window, cx| ...)` produces `impl Fn(&E, &mut Window, &mut App) + 'static`. Use the shared `crate::ui::UiCallback<T = ()>` alias for prop callbacks.

## 2. Embedded Fonts, Phosphor SVGs & `RenderImage` BGRA Rule
- **Fonts:** Register embedded static TTFs before `cx.open_window(...)`:
  ```rust
  let fonts: Vec<Cow<'static, [u8]>> = EMBEDDED_FONTS.iter().map(|b| Cow::Borrowed(*b)).collect();
  cx.text_system().add_fonts(fonts)?;
  ```
  Select by exact OpenType typographic family name (`"Geist"` via `FONT_UI` for UI text, `"Inter"` via `FONT_NUM` for numeric readouts), never filename. Verified via `gpui_platform::headless()` (which runs the identical `DirectWriteTextSystem` = `ParleyTextSystem` + `DirectWriteGlyphRenderer` as windowed mode) that all 4 embedded `Geist` v1.10.0 static TTFs (`400/500/600/700`) and all 4 embedded `Inter` v4.001 static TTFs (`400/500/600/700`, `upem=2048`, `usWidthClass=5`) resolve to 8 distinct `FontId`s with zero fallback to `Segoe UI`, normal glyph proportions, and isotropic DirectWrite rasterization (`'O'` `W/H >= 0.80` at `1.0x/1.25x/1.5x` in both `Grayscale` and `Subpixel` modes). Always set `.font_family(FONT_UI)` explicitly on reusable control builders (`primitives.rs`) so subtrees never depend solely on root inheritance. For aligned tabular numerals on file sizes, `%` deltas, counts, zoom readouts, and system metrics, apply `.font_family(FONT_NUM).font_features(tabular_nums())` (`tnum=1`, verified in `gpui_ce_parley = "=0.3.0"`).
- **Locked Desktop Utility Typography Scale (`crates/squozi-app/src/ui/theme.rs`, Brief #01-GPUI.10):** Always use centralized integer-px tokens (`11 / 12 / 13 / 16 / 20px`) instead of ad-hoc `text_size(px(...))` values:
  - `TEXT_MICRO` (`11px`, `LINE_HEIGHT_MICRO = 14px`): format conversion badges (`HEIC → JPEG`), status/savings badges (`Optimized` in `FONT_UI`, `-28%` in `FONT_NUM`), uppercase section overlines (`11px` Medium `500`), and Queue secondary file size lines (`11px` Regular `400`, `FONT_NUM` + `tnum`).
  - `TEXT_CONTROL` (`12px`, `LINE_HEIGHT_CONTROL = 16px`): toolbar buttons (`12px` Medium `500`), segmented controls (`12px` Regular inactive / Medium active), Preview floating pills (`FONT_UI` labels + `FONT_NUM` metrics), helper descriptions, footer counts, and status card body lines.
  - `TEXT_BODY` (`13px`, `LINE_HEIGHT_BODY = 18px`): Queue filenames and form labels (`13px` Regular `400` / Medium `500`), Card 2 group headers and top-bar active filename (`13px` Medium `500`), top-bar app title and Primary CTA (`13px` SemiBold `600`, `FONT_UI` + `FONT_NUM` for numeric count).
  - `TEXT_SECTION` (`16px`, SemiBold `600`, `LINE_HEIGHT_SECTION = 22px`): settings headings, modal titles, empty-state titles.
  - `TEXT_DISPLAY` (`20px`, SemiBold `600`, `LINE_HEIGHT_DISPLAY = 26px`): About dialog hero title.
- **Phosphor SVGs (Critical `text_color` Rule):** In `gpui-ce = "=0.3.0"`, `Svg::paint` checks `style.text.color` on the `Svg` element itself — it does **not** inherit `text_color` from parent `div()`s. Calling `svg().data(...)` without `.text_color(...)` on the `Svg` renders completely blank. Always pass an explicit color via `crate::ui::icons::icon(glyph, size, color)` (and use `.group(...)` + `.group_hover(...)` when parent hover changes the icon color). `svg().data(include_bytes!(...))` rasterizes directly via `SvgRenderer` without needing an `AssetSource`.
- **`RenderImage` Pixel Order (Critical):** `gpui::RenderImage` expects **BGRA** bytes, NOT RGBA. Always swap R↔B (`for pixel in rgba.as_chunks_mut::<4>().0 { pixel.swap(0, 2); }`) before wrapping `image::RgbaImage` in `RenderImage::new(vec![Frame::new(buffer)])` (see `crates/squozi-app/src/images.rs`).

## 3. Frameless Windows Titlebar, Snap Layouts & Taskbar Icon
- Open windows with:
  ```rust
  WindowOptions::default()
      .window_bounds(WindowBounds::Windowed(bounds))
      .window_min_size(size(px(960.), px(640.)))
      .is_resizable(true)
      .is_minimizable(true)
      .titlebar(Some(TitlebarOptions {
          title: Some("Squozi".into()),
          appears_transparent: true,
          ..Default::default()
      }))
  ```
- Bind regions with `.window_control_area(WindowControlArea::{Drag, Min, Max, Close})`:
  - `Drag` maps to `HTCAPTION` (drag-to-move, Aero Snap, double-click maximize/restore).
  - `Max` maps to `HTMAXBUTTON` (triggers Windows 11 Snap Layouts natively on hover).
  - **Caption button click rule:** Do **NOT** attach `.on_click(...)` to `Min`/`Max`/`Close` elements. `gpui_ce_windows` executes `SW_MINIMIZE`, `SW_MAXIMIZE`/`SW_NORMAL`, and `WM_CLOSE` natively in `handle_nc_mouse_up_msg` whenever GPUI leaves the non-client mouse-up unconsumed; attaching `.on_click` risks double-toggling Maximize. Keep only `.id(...)`, `.window_control_area(...)`, `.hover(...)`, and `.active(...)`. In Card 2's titleless top bar, apply `.rounded_tr(px(RADIUS_CARD)).rounded_smoothing(CARD_SMOOTHING)` on `cap-close` so the red hover/active fill matches Card 2's top-right `12px` squircle with zero corner bleed.
- **Windows 11 `1px` Black Window Border Fix (Verified in `gpui_ce_windows-0.3.0`):**
  - *Root cause:* `gpui_ce_windows` creates frameless windows with `WS_THICKFRAME` + `WS_EX_NOREDIRECTIONBITMAP` (`src/window.rs:494-514`), restores `rgrc[0].top = saved_top` in `WM_NCCALCSIZE` (`src/events.rs:769-790`), sets `hbrBackground = CreateSolidBrush(0x00000000)` (`src/window.rs:1546`), calls `DWMWA_USE_IMMERSIVE_DARK_MODE` only once at creation (from OS appearance), and never sets `DWMWA_BORDER_COLOR` or `DwmExtendFrameIntoClientArea`. On Windows 11 (`build >= 22000`), DWM's default `1px` outer border and unextended top non-client margin produce a dark/black `1px` line along the top/outer window frame.
  - *Fix (`crates/squozi-app/src/platform/windows/mod.rs`):* Extract the `HWND` via `raw_window_handle::HasWindowHandle` on `gpui::Window` (implemented in `gpui-ce-0.3.0/src/window.rs:9600`) and call:
    1. `DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE (33), &DWMWCP_ROUND (2), 4)` on Windows 11 (`build >= 22000`) to guarantee smooth native rounded corners.
    2. `DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR (34), &theme_border_colorref, 4)` on Windows 11 synced with `ResolvedTheme` (Light `0x00DDD5D0`, Dark `0x00483F3A`) — **never** `DWMWA_COLOR_NONE`, which disables Windows 11's `1px` anti-aliased corner stroke and leaves jagged corners.
    3. `DwmExtendFrameIntoClientArea(hwnd, &MARGINS { 0, 0, 1, 0 })` to eliminate the `1px` top non-client seam (safe because Layer 0 paints 100% opaque over the full viewport).
    4. `DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE (20), &is_dark, 4)` synced whenever `ResolvedTheme` changes.
    This preserves smooth anti-aliased Windows 11 rounded corners, native drop shadows, top-edge resize, Aero Snap, and Snap Layouts.
- **Taskbar Icon:** `gpui_ce_windows` loads icon resource ID `1` via `LoadImageW(module, PCWSTR(1), IMAGE_ICON, ...)`. Embed `assets/icons/squozi.ico` with `winresource::WindowsResource::new().set_icon_with_id("../../assets/icons/squozi.ico", "1")` in `crates/squozi-app/build.rs`. This links cleanly alongside `gpui-ce`'s default `windows-manifest` (`1 RT_MANIFEST`).

## 4. GPU Frosted Glass, Squircles & Shadows (`ui/glass_card.rs`)
- Main cards use `.rounded(px(12.)).rounded_smoothing(0.6)` (continuous squircle corners), `.backdrop_blur(px(blur_sigma))` (DirectX 11 downsampled separable Gaussian pass), vertical `linear_gradient(180.0, ...)` sheen, dual outset `BoxShadow` (Wide Lift + Tight Contact), and `.inset()` `BoxShadow` for the top-lit specular sheen.
- **DirectX 11 Atlas Bilinear Edge-Bleed Fix (Verified in `gpui_ce_windows-0.3.0` & `gpui_ce_render-0.3.0`):**
  - *Root cause:* `DirectXAtlasTexture::allocate` (`directx_atlas.rs:317`) allocates tiles with `padding: 0` against `(0, 0, 0, 0)` atlas texels, `DirectXGlobalElements::new` (`directx_renderer.rs:1765-1768`) binds `D3D11_FILTER_MIN_MAG_MIP_LINEAR` + `D3D11_TEXTURE_ADDRESS_WRAP`, and `atlas_texture_coordinates` (`common.rs:296-305`) maps `unit_position ∈ [0, 1]` with no half-texel inset. Stretching a small `160×100` Layer 0 `RenderImage` via `img(layer0)` causes the outer `0.5` texel along all 4 window edges (`~4px` logical) to blend with transparent-black atlas padding, creating a soft dark vignette along all 4 edges.
  - *Fix (`ui/layer0.rs`, `ui/workspace.rs`, `ui/glass_card.rs`):* Render Layer 0 at `164×104` (`2px` software `CLAMP_TO_EDGE` border on all 4 sides) and paint it via `window.paint_image(bounds, layer0_image_bounds(viewport), ...)` so `paint_image` crops `sub_tile` to the inner `160×100` region while the bilinear sampler reads strictly opaque replicated border texels.
- **Outset Shadow Interior & Rounded Clipping (Critical):** `gpui_ce_render`'s outset shadow shader does not knock out the element interior, so `glass_card` restores an aligned opaque Layer 0 backdrop before `.backdrop_blur(...)` + sheen. **Never** rely on `overflow_hidden()` for rounded corner clipping: `overflow_hidden()` in `gpui-ce = "=0.3.0"` applies a rectangular `ContentMask` scissor (not a rounded clip), causing square corner bleed on child overlays or images. Always apply matching corner radii to child overlays touching rounded boundaries (e.g., `rounded_tr`/`rounded_br` on Preview's Split tint overlay) and paint clipped images via `window.paint_image(...)` with explicit `Corners` SDF radii.
- **Backdrop Blur Draw Order & No `.opacity(< 1.0)` on Blurred Pills:** `gpui-ce = "=0.3.0"` assigns overlapping primitives strictly increasing `DrawOrder`s (`BoundsTree::insert`), so `GlassCard`'s `BackdropFilter` commits before child `PolychromeSprite`s (such as the Preview image) as long as the backdrop div is painted before the content container. Never combine `.opacity(< 1.0)` with `.backdrop_blur(...)` on floating pills: `window.with_element_opacity` wraps the element in a full-viewport `FilterBoundary(Isolated)` + `dx_snapshot_backdrop` copy on every frame. Modulate pill `bg`, `border`, `shadow`, and `text_color` alphas directly via `with_alpha(...)` so `isolated_target_count` stays `0`.
- **Pointer-Transparent Rim Overlays:** The inset specular and topmost `1.5px` `glass_rim` overlays must remain plain `div()`s with no `.id(...)`, listeners, cursor, hover, or group so `gpui-ce`'s `should_insert_hitbox` stays `false` and child controls receive all pointer events.
- **Zero Focus Glow:** Reserve a `1.5px` border (`.border(px(1.5))`) on focusable controls and style keyboard focus strictly with `.focus_visible(move |s| s.border_color(accent))`.

## 5. Virtualized Lists, Actions & OS Drag & Drop
- **Frameless Queue (`uniform_list`), Flat Footer (`2B`) & Option 2 Sidebar Toggle:** `uniform_list("queue-uniform-list", len, ...).track_scroll(&self.queue_scroll).w_full().flex_1().min_h_0()` sits directly on Card 1's glass surface with subtle inset item dividers and a flat `40px` bottom footer (`300 images` left, `ButtonKind::Glass` `Output` button right). Card 1 Tier 2 provides a single macOS-style `SidebarSimple` toggle for Queue visibility, while the `8px` splitter supports resize (`228..=400px`) and double-click to toggle full-width Queue alongside `Ctrl+1` / `Ctrl+2`.
- **Actions & Key Bindings:** Declare via `actions!(squozi, [ToggleQueue, TogglePreview, FocusNext, FocusPrevious]);`, bind globally with `cx.bind_keys([KeyBinding::new("ctrl-1", ToggleQueue, Some(WORKSPACE_KEY_CONTEXT)), ...])`, and handle via `.key_context(WORKSPACE_KEY_CONTEXT).on_action(...)` on the focused root element.
- **OS Drag & Drop (`ExternalPaths`):** `gpui_ce_windows` registers `IDropTarget` natively. Attach `.on_drag_move::<ExternalPaths>(...)` (downcasting `event.dragged_item().downcast_ref::<ExternalPaths>()`), `.on_file_drop_exit(...)`, and `.on_drop::<ExternalPaths>(...)` on Card 1, and gate the drop-hover overlay with `cx.active_drag().is_some_and(|d| d.value.downcast_ref::<ExternalPaths>().is_some())`.
- **Bounds & Appearance Observers:** Store `cx.observe_window_bounds(window, ...)` and `cx.observe_window_appearance(window, ...)` subscriptions on the root entity so viewport metrics, DPI, and Windows theme/transparency updates stay live.
