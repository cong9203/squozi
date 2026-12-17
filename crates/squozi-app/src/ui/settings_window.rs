//! Non-modal, single-instance 2-Layer `SettingsWindow` (`780x540` default, `min 680x480`).
//!
//! - **Layer 1 (Content Canvas):** Clean solid canvas surface with direct-on-canvas setting rows
//!   separated by `1px` hairlines (no redundant nested card stacks).
//! - **Layer 2 (Floating Glass Sidebar):** Glass surface matching the active `SurfaceStyle`
//!   (`Frosted` `10px` blur / `Transparent` `48px` blur / `Solid` `0px` blur) with a subtle
//!   bottom-left ambient tint painted *beneath* `.backdrop_blur(...)` (strictly zero `.opacity(< 1.0)`
//!   on any blur ancestor, `isolated_target_count == 0`) and Phosphor SVG icons for all 6 tabs.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, BoxShadow, Context, Corners, Div, FocusHandle,
    FontWeight, KeyDownEvent, MouseButton, ObjectFit, Pixels, Render, RenderImage, Rgba, Size,
    Subscription, Transformation, WeakEntity, Window, WindowControlArea, canvas, div, img,
    prelude::*, px, radians,
};
use squozi_core::{
    AccentColor, AppSettings, BackdropEnvironment, BackdropStatus, CanvasTone, CompressionPreset,
    ExistingFilePolicy, MetadataMode, OutputFormat, OutputModeKind, QueueViewMode, ResolvedTheme,
    SettingsPaths, SurfaceStyle, TargetFormat, ThemeMode, default_batch_workers, format_bytes,
    max_allowed_workers, save_settings,
};

use crate::images::load_titlebar_logo;
use crate::platform::windows::{
    WindowsEnvironment, configure_frameless_window_border, reveal_window_after_first_frame,
    sync_window_theme_frame,
};
use crate::ui::icons::{Icon, icon};
use crate::ui::layer0::{Layer0Key, build_sidebar_ambient_image, layer0_image_bounds};
use crate::ui::primitives::{
    ButtonKind, ControlAnimState, FOCUS_RING_PX, SegmentClickCallback, SegmentOptionItem,
    accent_swatch, badge, button, disabled_button, hairline, inline_text_field,
    raised_segmented_control, toggle_switch_animated,
};
use crate::ui::theme::{
    CARD_SMOOTHING, FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_CONTROL, LINE_HEIGHT_DISPLAY,
    LINE_HEIGHT_MICRO, LINE_HEIGHT_SECTION, RADIUS_CARD, RADIUS_CONTROL, TEXT_BODY, TEXT_CONTROL,
    TEXT_DISPLAY, TEXT_MICRO, TEXT_SECTION, Theme, from_core, tabular_nums, transparent,
    with_alpha,
};
use crate::ui::workspace::WorkspaceView;
use crate::workers::batch::strip_verbatim_prefix;
use crate::workers::preview::PreviewCacheStats;
use crate::workers::updater::{UpdateStatus, can_restart_for_update};

pub const SETTINGS_DEFAULT_WIDTH: f32 = 780.0;
pub const SETTINGS_DEFAULT_HEIGHT: f32 = 540.0;
pub const SETTINGS_MIN_WIDTH: f32 = 680.0;
pub const SETTINGS_MIN_HEIGHT: f32 = 480.0;
const SIDEBAR_WIDTH: f32 = 204.0;
const SIDEBAR_INSET: f32 = 8.0;
const TOP_BAR_HEIGHT: f32 = 40.0;

const GITHUB_REPO_URL: &str = "https://github.com/cong9203/squozi";
const GITHUB_RELEASES_URL: &str = "https://github.com/cong9203/squozi/releases";

const THIRD_PARTY_LICENSES: &[(&str, &str, &str)] = &[
    (
        "GPUI-CE",
        "Apache-2.0",
        "GPU-accelerated desktop UI framework (DirectX 11)",
    ),
    (
        "MozJPEG (mozjpeg-rs)",
        "BSD-3-Clause / IJG",
        "High-efficiency lossy JPEG encoder",
    ),
    ("oxipng", "MIT", "Lossless PNG optimizer"),
    (
        "quantizr",
        "MIT",
        "Perceptual palette quantizer for lossy PNG",
    ),
    (
        "libwebp (webp)",
        "BSD-3-Clause / MIT",
        "Lossy and lossless WebP encoder",
    ),
    ("heifer", "MIT / Apache-2.0", "Pure-Rust HEIC/HEIF decoder"),
    (
        "zune-jpeg",
        "MIT / Apache-2.0 / Zlib",
        "Fast pure-Rust JPEG decoder",
    ),
    (
        "rayon",
        "MIT / Apache-2.0",
        "Data-parallel work-stealing batch thread pool",
    ),
    (
        "Velopack",
        "MIT",
        "Windows installer and offline-safe auto-updater",
    ),
    ("Phosphor Icons", "MIT", "Crisp vector UI iconography"),
    (
        "Geist & Inter",
        "SIL OFL 1.1",
        "UI and tabular-numeral typography",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Appearance,
    Defaults,
    OutputSafety,
    Performance,
    About,
}

impl SettingsTab {
    pub const ALL: [(Self, &'static str, Icon); 6] = [
        (Self::General, "General", Icon::SlidersHorizontal),
        (Self::Appearance, "Appearance", Icon::Palette),
        (Self::Defaults, "Defaults", Icon::Gear),
        (Self::OutputSafety, "Output & Safety", Icon::ShieldCheck),
        (Self::Performance, "Performance", Icon::Gauge),
        (Self::About, "About", Icon::Info),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTextField {
    DefaultSubfolder,
    DefaultSuffix,
}

/// Identifies which Save Mode detail input is visible in `Settings -> Defaults`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultSaveField {
    Subfolder,
    Suffix,
    CustomFolder,
}

/// Returns `true` when `SurfaceStyle` disables `Ambient Tint` and `Canvas Tone` controls.
#[must_use]
pub const fn surface_disables_ambient_controls(style: SurfaceStyle) -> bool {
    matches!(style, SurfaceStyle::Solid)
}

/// Returns the single conditional Save Mode field visible in `Settings -> Defaults`.
#[must_use]
pub const fn visible_default_save_field(kind: OutputModeKind) -> Option<DefaultSaveField> {
    match kind {
        OutputModeKind::Subfolder => Some(DefaultSaveField::Subfolder),
        OutputModeKind::Suffix => Some(DefaultSaveField::Suffix),
        OutputModeKind::CustomFolder => Some(DefaultSaveField::CustomFolder),
        OutputModeKind::Overwrite => None,
    }
}

/// Formats the live Preview RAM cache readout (e.g., `"24.8 MB · 2 images"` or `"0 B · Empty"`).
#[must_use]
pub fn format_preview_cache_summary(stats: PreviewCacheStats) -> String {
    if stats.entry_count == 0 || stats.total_bytes == 0 {
        "0 B · Empty".to_string()
    } else {
        let noun = if stats.entry_count == 1 {
            "image"
        } else {
            "images"
        };
        format!(
            "{} · {} {noun}",
            format_bytes(stats.total_bytes),
            stats.entry_count
        )
    }
}

fn on_seg_click(
    cx: &Context<SettingsView>,
    f: impl Fn(&mut SettingsView, &mut Context<SettingsView>) + 'static,
) -> SegmentClickCallback {
    let listener = cx.listener(move |this, _: &(), _, cx| f(this, cx));
    Box::new(move |w, cx| listener(&(), w, cx))
}

fn save_mode_label(kind: OutputModeKind) -> &'static str {
    match kind {
        OutputModeKind::Subfolder => "Subfolder",
        OutputModeKind::Suffix => "Suffix",
        OutputModeKind::CustomFolder => "Custom Folder",
        OutputModeKind::Overwrite => "Overwrite",
    }
}

pub struct SettingsView {
    os_env: WindowsEnvironment,
    last_synced_theme: Option<ResolvedTheme>,
    settings: AppSettings,
    settings_paths: SettingsPaths,
    active_tab: SettingsTab,
    active_text_field: Option<SettingsTextField>,
    update_status: UpdateStatus,
    batch_running: bool,
    preview_cache_stats: PreviewCacheStats,
    workspace: WeakEntity<WorkspaceView>,
    app_logo: Option<Arc<RenderImage>>,
    sidebar_ambient_cache: Option<(Layer0Key, Arc<RenderImage>)>,
    control_anims: HashMap<&'static str, ControlAnimState>,
    confirm_reset_open: bool,
    default_save_dropdown_open: bool,
    default_save_trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    licenses_modal_open: bool,
    status_note: Option<String>,
    focus_root: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        settings: AppSettings,
        settings_paths: SettingsPaths,
        update_status: UpdateStatus,
        batch_running: bool,
        preview_cache_stats: PreviewCacheStats,
        workspace: WeakEntity<WorkspaceView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let os_env = WindowsEnvironment::query();
        configure_frameless_window_border(window, os_env.is_win11);
        let resolved = settings.theme_mode.resolve(os_env.system_dark_mode);
        sync_window_theme_frame(window, os_env.is_win11, resolved.is_dark());
        reveal_window_after_first_frame(window, false);

        let focus_root = cx.focus_handle();
        window.focus(&focus_root, cx);

        let subs = vec![
            cx.observe_window_bounds(window, |this, _, cx| {
                this.default_save_dropdown_open = false;
                cx.notify();
            }),
            cx.observe_window_appearance(window, |this, _, cx| {
                this.os_env = WindowsEnvironment::query();
                cx.notify();
            }),
        ];

        Self {
            os_env,
            last_synced_theme: Some(resolved),
            settings,
            settings_paths,
            active_tab: SettingsTab::General,
            active_text_field: None,
            update_status,
            batch_running,
            preview_cache_stats,
            workspace,
            app_logo: load_titlebar_logo(),
            sidebar_ambient_cache: None,
            control_anims: HashMap::new(),
            confirm_reset_open: false,
            default_save_dropdown_open: false,
            default_save_trigger_bounds: Rc::new(Cell::new(Bounds::default())),
            licenses_modal_open: false,
            status_note: None,
            focus_root,
            _subscriptions: subs,
        }
    }

    /// Live-syncs Velopack update status, batch-running state, and Preview RAM cache stats.
    pub fn sync_runtime_state(
        &mut self,
        status: UpdateStatus,
        batch_running: bool,
        preview_cache_stats: PreviewCacheStats,
        cx: &mut Context<Self>,
    ) {
        self.update_status = status;
        self.batch_running = batch_running;
        self.preview_cache_stats = preview_cache_stats;
        cx.notify();
    }

    fn record_anim(&mut self, key: &'static str, from: usize, to: usize) {
        if from == to {
            return;
        }
        let entry = self
            .control_anims
            .entry(key)
            .or_insert_with(|| ControlAnimState::static_at(from));
        entry.transition(from, to);
    }

    fn anim_state(&self, key: &'static str, current_idx: usize) -> ControlAnimState {
        self.control_anims
            .get(key)
            .copied()
            .unwrap_or_else(|| ControlAnimState::static_at(current_idx))
    }

    fn ensure_sidebar_ambient(&mut self, key: Layer0Key) -> Arc<RenderImage> {
        if let Some((cached_key, img)) = &self.sidebar_ambient_cache
            && *cached_key == key
        {
            return img.clone();
        }
        let img = build_sidebar_ambient_image(key).unwrap_or_else(|err| {
            eprintln!("[Squozi] Warning: Sidebar ambient image build failed: {err}");
            Arc::new(RenderImage::new(Vec::new()))
        });
        self.sidebar_ambient_cache = Some((key, img.clone()));
        img
    }

    fn trigger_check_for_updates(&mut self, cx: &mut Context<Self>) {
        self.status_note = None;
        let _ = self.workspace.update(cx, |ws, cx| ws.check_for_updates(cx));
        cx.notify();
    }

    fn trigger_download_update(&mut self, cx: &mut Context<Self>) {
        self.status_note = None;
        let _ = self.workspace.update(cx, |ws, cx| ws.download_update(cx));
        cx.notify();
    }

    fn trigger_restart_and_update(&mut self, cx: &mut Context<Self>) {
        if !can_restart_for_update(&self.update_status, self.batch_running) {
            self.status_note =
                Some("Wait for batch compression to finish before restarting".to_string());
            cx.notify();
            return;
        }
        let _ = self
            .workspace
            .update(cx, |ws, cx| ws.restart_and_apply_update(cx));
    }

    fn commit_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.sanitize();
        if let Err(err) = save_settings(&self.settings_paths, &self.settings) {
            self.status_note = Some(format!("Failed to save settings: {err}"));
        }
        let updated = self.settings.clone();
        let _ = self
            .workspace
            .update(cx, |ws, cx| ws.apply_settings_update(updated, cx));
        cx.notify();
    }

    fn confirm_reset_all_defaults(&mut self, cx: &mut Context<Self>) {
        self.active_text_field = None;
        self.confirm_reset_open = false;
        self.default_save_dropdown_open = false;
        self.settings = AppSettings::default();
        self.status_note = Some("All settings reset to defaults".to_string());
        self.commit_settings(cx);
    }

    fn clear_preview_cache(&mut self, cx: &mut Context<Self>) {
        self.preview_cache_stats = PreviewCacheStats::default();
        let _ = self
            .workspace
            .update(cx, |ws, cx| ws.clear_preview_cache(cx));
        self.status_note = Some("Live Preview RAM cache cleared".to_string());
        cx.notify();
    }

    fn open_settings_folder(&mut self, cx: &mut Context<Self>) {
        let _ = std::fs::create_dir_all(&self.settings_paths.settings_dir);
        let clean = strip_verbatim_prefix(&self.settings_paths.settings_dir);
        match std::process::Command::new("explorer").arg(&clean).spawn() {
            Ok(_) => self.status_note = Some(format!("Opened {}", clean.display())),
            Err(err) => self.status_note = Some(format!("Failed to open folder: {err}")),
        }
        cx.notify();
    }

    fn pick_default_custom_folder(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("Select Default Custom Output Folder")
                        .pick_folder()
                })
                .await;
            if let Some(dir) = picked {
                let _ = this.update(cx, |view, cx| {
                    view.settings.default_custom_folder = Some(dir);
                    view.commit_settings(cx);
                });
            }
        })
        .detach();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if self.licenses_modal_open {
            if key == "escape" {
                self.licenses_modal_open = false;
                cx.notify();
            }
            return;
        }
        if self.default_save_dropdown_open && key == "escape" {
            self.default_save_dropdown_open = false;
            cx.notify();
            return;
        }
        if self.confirm_reset_open && key == "escape" {
            self.confirm_reset_open = false;
            cx.notify();
            return;
        }

        let Some(field) = self.active_text_field else {
            return;
        };
        if key == "escape" || key == "enter" {
            self.active_text_field = None;
            self.commit_settings(cx);
            return;
        }
        if key == "backspace" {
            match field {
                SettingsTextField::DefaultSubfolder => {
                    self.settings.default_subfolder_name.pop();
                }
                SettingsTextField::DefaultSuffix => {
                    self.settings.default_suffix.pop();
                }
            }
            self.commit_settings(cx);
            return;
        }
        if !ev.keystroke.modifiers.control
            && !ev.keystroke.modifiers.alt
            && let Some(ch) = ev.keystroke.key_char.as_deref()
        {
            for c in ch.chars() {
                if !c.is_control()
                    && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                {
                    match field {
                        SettingsTextField::DefaultSubfolder
                            if self.settings.default_subfolder_name.len() < 48 =>
                        {
                            self.settings.default_subfolder_name.push(c);
                        }
                        SettingsTextField::DefaultSuffix
                            if self.settings.default_suffix.len() < 32 =>
                        {
                            self.settings.default_suffix.push(c);
                        }
                        _ => {}
                    }
                }
            }
            self.commit_settings(cx);
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let resolved_theme = self
            .settings
            .theme_mode
            .resolve(self.os_env.system_dark_mode);
        if self.last_synced_theme != Some(resolved_theme) {
            sync_window_theme_frame(window, self.os_env.is_win11, resolved_theme.is_dark());
            self.last_synced_theme = Some(resolved_theme);
        }

        let backdrop_status = BackdropStatus::resolve(BackdropEnvironment {
            surface_style: self.settings.surface_style,
            is_win11: self.os_env.is_win11,
            os_transparency_enabled: self.os_env.transparency_enabled,
        });
        let effective_glass = backdrop_status.is_glass_active();
        let effective_surface = backdrop_status.effective_surface(self.settings.surface_style);
        let glass_params = effective_surface.glass_params();

        // Sidebar theme reflects the active SurfaceStyle (Layer 2 glass); content canvas stays
        // clean & solid (Layer 1).
        let sidebar_theme = Theme::new(
            resolved_theme,
            self.settings.accent_color,
            self.settings.canvas_tone,
            effective_glass,
            glass_params,
        );
        let content_theme = Theme::new(
            resolved_theme,
            self.settings.accent_color,
            self.settings.canvas_tone,
            false,
            SurfaceStyle::Solid.glass_params(),
        );

        let sidebar_ambient = if effective_glass {
            let key = Layer0Key::new(
                resolved_theme,
                self.settings.accent_color,
                self.settings.canvas_tone,
                glass_params.glow_intensity,
                self.settings.ambient_tint,
            );
            Some(self.ensure_sidebar_ambient(key))
        } else {
            None
        };

        let top_bar = render_settings_top_bar(&content_theme);
        let sidebar = render_settings_sidebar(&sidebar_theme, sidebar_ambient, self.active_tab, cx);
        let content = match self.active_tab {
            SettingsTab::General => self.render_general_tab(&content_theme, cx),
            SettingsTab::Appearance => {
                self.render_appearance_tab(&content_theme, resolved_theme, backdrop_status, cx)
            }
            SettingsTab::Defaults => self.render_defaults_tab(&content_theme, cx),
            SettingsTab::OutputSafety => self.render_output_safety_tab(&content_theme, cx),
            SettingsTab::Performance => self.render_performance_tab(&content_theme, cx),
            SettingsTab::About => self.render_about_tab(&content_theme, cx),
        };

        let mut content_col = div()
            .id("settings-content-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px(px(28.))
            .py(px(22.))
            .child(div().max_w(px(520.)).w_full().child(content));

        if let Some(note) = &self.status_note {
            content_col = content_col.child(
                div()
                    .mt(px(16.))
                    .max_w(px(520.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(RADIUS_CONTROL))
                    .bg(content_theme.surface_subtle)
                    .border_1()
                    .border_color(content_theme.border_hairline)
                    .font_family(FONT_UI)
                    .text_size(px(TEXT_CONTROL))
                    .line_height(px(LINE_HEIGHT_CONTROL))
                    .text_color(content_theme.text_secondary)
                    .child(note.clone()),
            );
        }

        let viewport = window.viewport_size();
        let mut root = div()
            .id("settings-window-root")
            .relative()
            .track_focus(&self.focus_root)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.handle_key_down(ev, cx);
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(content_theme.surface_opaque)
            .font_family(FONT_UI)
            .text_color(content_theme.text_primary)
            .child(top_bar)
            .child(hairline(&content_theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .w(px(SIDEBAR_WIDTH + SIDEBAR_INSET * 2.0))
                            .h_full()
                            .flex_none()
                            .p(px(SIDEBAR_INSET))
                            .child(sidebar),
                    )
                    .child(content_col),
            );

        if self.default_save_dropdown_open {
            root = root.child(render_default_save_dropdown_menu(
                &content_theme,
                self.settings.default_output_mode_kind,
                self.default_save_trigger_bounds.get(),
                viewport,
                cx,
            ));
        }

        if self.licenses_modal_open {
            root = root.child(render_licenses_modal(&content_theme, cx));
        }

        root
    }
}

impl SettingsView {
    #[inline(never)]
    fn render_general_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let view_idx = usize::from(self.settings.default_queue_view == QueueViewMode::Compact);
        let remember_bounds = self.settings.remember_window_bounds;
        let open_after_batch = self.settings.open_output_after_batch;

        let reset_section = if self.confirm_reset_open {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .pt(px(14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(TEXT_BODY))
                                .line_height(px(LINE_HEIGHT_BODY))
                                .text_color(t.status_error)
                                .child("Are you sure?"),
                        )
                        .child(row_caption(
                            t,
                            "This restores every preference to its factory default.",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .flex_none()
                        .child(
                            button(
                                t,
                                "set-reset-cancel",
                                ButtonKind::Secondary,
                                None,
                                Some("Cancel".into()),
                                None,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_reset_open = false;
                                cx.notify();
                            })),
                        )
                        .child(
                            button(
                                t,
                                "set-reset-confirm",
                                ButtonKind::Secondary,
                                None,
                                Some("Confirm Reset".into()),
                                None,
                            )
                            .border_color(t.status_error)
                            .text_color(t.status_error)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_reset_all_defaults(cx);
                            })),
                        ),
                )
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .pt(px(14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(field_label(t, "Reset All Settings to Defaults"))
                        .child(row_caption(
                            t,
                            "Restores appearance, defaults, output, and performance preferences.",
                        )),
                )
                .child(
                    button(
                        t,
                        "set-reset-defaults",
                        ButtonKind::Secondary,
                        None,
                        Some("Reset...".into()),
                        None,
                    )
                    .text_color(t.status_error)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_reset_open = true;
                        cx.notify();
                    })),
                )
        };

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tab_heading(
                t,
                "General",
                "Workspace behavior and settings storage.",
            ))
            .child(setting_row(
                t,
                "Default Queue View",
                Some("Applied when opening a new Squozi session."),
                div().w(px(176.)).child(raised_segmented_control(
                    t,
                    "set-seg-qview",
                    self.anim_state("set-seg-qview", view_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-qview-card",
                            label: "Card",
                            selected: self.settings.default_queue_view == QueueViewMode::Card,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = usize::from(
                                    this.settings.default_queue_view == QueueViewMode::Compact,
                                );
                                this.record_anim("set-seg-qview", from, 0);
                                this.settings.default_queue_view = QueueViewMode::Card;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-qview-compact",
                            label: "Compact",
                            selected: self.settings.default_queue_view == QueueViewMode::Compact,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = usize::from(
                                    this.settings.default_queue_view == QueueViewMode::Compact,
                                );
                                this.record_anim("set-seg-qview", from, 1);
                                this.settings.default_queue_view = QueueViewMode::Compact;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            .child(hairline(t))
            .child(setting_row(
                t,
                "Remember Window Size & Position",
                Some("Restores your last window bounds on startup, clamped to connected displays."),
                toggle_switch_animated(
                    t,
                    "set-remember-bounds",
                    remember_bounds,
                    self.anim_state("set-remember-bounds", usize::from(remember_bounds)),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let from = usize::from(this.settings.remember_window_bounds);
                    this.settings.remember_window_bounds = !this.settings.remember_window_bounds;
                    this.record_anim(
                        "set-remember-bounds",
                        from,
                        usize::from(this.settings.remember_window_bounds),
                    );
                    this.commit_settings(cx);
                })),
            ))
            .child(hairline(t))
            .child(setting_row(
                t,
                "Open Output Folder After Batch",
                Some("Automatically opens Explorer when a batch finishes writing output files."),
                toggle_switch_animated(
                    t,
                    "set-open-after-batch",
                    open_after_batch,
                    self.anim_state("set-open-after-batch", usize::from(open_after_batch)),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let from = usize::from(this.settings.open_output_after_batch);
                    this.settings.open_output_after_batch = !this.settings.open_output_after_batch;
                    this.record_anim(
                        "set-open-after-batch",
                        from,
                        usize::from(this.settings.open_output_after_batch),
                    );
                    this.commit_settings(cx);
                })),
            ))
            .child(hairline(t))
            .child(setting_row(
                t,
                "Settings Storage",
                Some(self.settings_paths.mode.display_name()),
                button(
                    t,
                    "set-open-folder",
                    ButtonKind::Secondary,
                    Some(Icon::FolderOpen),
                    Some("Open Settings Folder".into()),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_settings_folder(cx);
                })),
            ))
            .child(
                div()
                    .mt(px(10.))
                    .border_t_1()
                    .border_color(t.border_hairline)
                    .child(reset_section),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_appearance_tab(
        &self,
        t: &Theme,
        resolved_theme: ResolvedTheme,
        backdrop_status: BackdropStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme_idx = match self.settings.theme_mode {
            ThemeMode::Light => 0,
            ThemeMode::Dark => 1,
            ThemeMode::System => 2,
        };
        let surface_idx = self.settings.surface_style.to_index() as usize;
        let tone_idx = usize::from(self.settings.canvas_tone == CanvasTone::DeepTinted);
        let ambient_disabled = surface_disables_ambient_controls(self.settings.surface_style);

        let mut swatch_row = div().flex().flex_row().items_center().gap(px(6.));
        for (idx, accent) in AccentColor::ALL.into_iter().enumerate() {
            let swatch_rgba = from_core(accent.palette(resolved_theme).core);
            swatch_row = swatch_row.child(
                accent_swatch(
                    t,
                    ("set-accent", idx),
                    swatch_rgba,
                    self.settings.accent_color == accent,
                    None,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.accent_color = accent;
                    this.commit_settings(cx);
                })),
            );
        }

        let ambient_toggle = if ambient_disabled {
            // Non-interactive muted pill toggle (zero .opacity() on any ancestor).
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(42.))
                .h(px(24.))
                .child(
                    div()
                        .relative()
                        .w(px(38.))
                        .h(px(20.))
                        .rounded_full()
                        .bg(with_alpha(t.toggle_off_track, 0.45))
                        .child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .left(px(if self.settings.ambient_tint {
                                    16.0
                                } else {
                                    2.0
                                }))
                                .w(px(20.))
                                .h(px(16.))
                                .rounded_full()
                                .bg(with_alpha(t.text_muted, 0.55)),
                        ),
                )
                .into_any_element()
        } else {
            let checked = self.settings.ambient_tint;
            toggle_switch_animated(
                t,
                "set-ambient-tint",
                checked,
                self.anim_state("set-ambient-tint", usize::from(checked)),
                None,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let from = usize::from(this.settings.ambient_tint);
                this.settings.ambient_tint = !this.settings.ambient_tint;
                this.record_anim(
                    "set-ambient-tint",
                    from,
                    usize::from(this.settings.ambient_tint),
                );
                this.commit_settings(cx);
            }))
            .into_any_element()
        };

        let canvas_tone_control = if ambient_disabled {
            let muted_fg = with_alpha(t.text_muted, 0.65);
            div()
                .w(px(208.))
                .p(px(2.))
                .rounded(px(RADIUS_CONTROL))
                .bg(with_alpha(t.surface_subtle, 0.65))
                .border_1()
                .border_color(t.border_hairline)
                .flex()
                .flex_row()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(muted_fg)
                        .child("Subtle"),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(muted_fg)
                        .child("Deep Tinted"),
                )
                .into_any_element()
        } else {
            div()
                .w(px(208.))
                .child(raised_segmented_control(
                    t,
                    "set-seg-tone",
                    self.anim_state("set-seg-tone", tone_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-tone-subtle",
                            label: "Subtle",
                            selected: self.settings.canvas_tone == CanvasTone::Subtle,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = usize::from(
                                    this.settings.canvas_tone == CanvasTone::DeepTinted,
                                );
                                this.record_anim("set-seg-tone", from, 0);
                                this.settings.canvas_tone = CanvasTone::Subtle;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-tone-deep",
                            label: "Deep Tinted",
                            selected: self.settings.canvas_tone == CanvasTone::DeepTinted,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = usize::from(
                                    this.settings.canvas_tone == CanvasTone::DeepTinted,
                                );
                                this.record_anim("set-seg-tone", from, 1);
                                this.settings.canvas_tone = CanvasTone::DeepTinted;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                ))
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tab_heading(
                t,
                "Appearance",
                "Live-applied theme, accent, and optical glass material.",
            ))
            .child(setting_row(
                t,
                "Theme",
                None,
                div().w(px(228.)).child(raised_segmented_control(
                    t,
                    "set-seg-theme",
                    self.anim_state("set-seg-theme", theme_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-theme-light",
                            label: "Light",
                            selected: self.settings.theme_mode == ThemeMode::Light,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.theme_mode {
                                    ThemeMode::Light => 0,
                                    ThemeMode::Dark => 1,
                                    ThemeMode::System => 2,
                                };
                                this.record_anim("set-seg-theme", from, 0);
                                this.settings.theme_mode = ThemeMode::Light;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-theme-dark",
                            label: "Dark",
                            selected: self.settings.theme_mode == ThemeMode::Dark,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.theme_mode {
                                    ThemeMode::Light => 0,
                                    ThemeMode::Dark => 1,
                                    ThemeMode::System => 2,
                                };
                                this.record_anim("set-seg-theme", from, 1);
                                this.settings.theme_mode = ThemeMode::Dark;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-theme-system",
                            label: "System",
                            selected: self.settings.theme_mode == ThemeMode::System,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.theme_mode {
                                    ThemeMode::Light => 0,
                                    ThemeMode::Dark => 1,
                                    ThemeMode::System => 2,
                                };
                                this.record_anim("set-seg-theme", from, 2);
                                this.settings.theme_mode = ThemeMode::System;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            .child(hairline(t))
            .child(setting_row(t, "Accent Color", None, swatch_row))
            .child(hairline(t))
            .child(setting_row(
                t,
                "Surface Style",
                Some("Controls GPU frosted glass translucency across cards and sidebar."),
                div().w(px(248.)).child(raised_segmented_control(
                    t,
                    "set-seg-surface",
                    self.anim_state("set-seg-surface", surface_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-surf-transparent",
                            label: "Transparent",
                            selected: self.settings.surface_style == SurfaceStyle::Transparent,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = this.settings.surface_style.to_index() as usize;
                                this.record_anim("set-seg-surface", from, 0);
                                this.settings.surface_style = SurfaceStyle::Transparent;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-surf-frosted",
                            label: "Frosted",
                            selected: self.settings.surface_style == SurfaceStyle::Frosted,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = this.settings.surface_style.to_index() as usize;
                                this.record_anim("set-seg-surface", from, 1);
                                this.settings.surface_style = SurfaceStyle::Frosted;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-surf-solid",
                            label: "Solid",
                            selected: self.settings.surface_style == SurfaceStyle::Solid,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = this.settings.surface_style.to_index() as usize;
                                this.record_anim("set-seg-surface", from, 2);
                                this.settings.surface_style = SurfaceStyle::Solid;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            .child(hairline(t))
            .child(setting_row_muted(
                t,
                "Ambient Tint",
                Some("Adds a soft accent glow behind translucent cards and sidebar."),
                ambient_disabled,
                ambient_toggle,
            ))
            .child(hairline(t))
            .child(setting_row_muted(
                t,
                "Canvas Tone",
                Some("Controls the base contrast behind frosted glass surfaces."),
                ambient_disabled,
                canvas_tone_control,
            ))
            .child(
                div()
                    .pt(px(2.))
                    .font_family(FONT_UI)
                    .text_size(px(TEXT_MICRO))
                    .line_height(px(LINE_HEIGHT_MICRO))
                    .text_color(t.text_muted)
                    .child(format!(
                        "Backdrop status: {}",
                        backdrop_status.status_label()
                    )),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_defaults_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let fmt_idx = match self.settings.default_output_format {
            OutputFormat::KeepOriginal => 0,
            OutputFormat::Jpeg => 1,
            OutputFormat::Png => 2,
            OutputFormat::Webp => 3,
        };
        let preset_idx = match self.settings.default_preset {
            CompressionPreset::Quality => 0,
            CompressionPreset::Balanced => 1,
            CompressionPreset::Smallest => 2,
            CompressionPreset::Custom => 3,
        };
        let meta_idx = match self.settings.default_metadata_mode {
            MetadataMode::StripGps => 0,
            MetadataMode::StripAll => 1,
            MetadataMode::KeepAll => 2,
        };

        let bounds_capture = self.default_save_trigger_bounds.clone();
        let hover_bg = t.surface_hover;
        let pressed_bg = t.surface_pressed;
        let save_dropdown = div()
            .id("set-def-save-dropdown")
            .relative()
            .w(px(196.))
            .h(px(30.))
            .px(px(10.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .rounded(px(RADIUS_CONTROL))
            .bg(t.surface_control)
            .border(px(if self.default_save_dropdown_open {
                FOCUS_RING_PX
            } else {
                1.0
            }))
            .border_color(if self.default_save_dropdown_open {
                t.accent_core
            } else {
                t.border_control
            })
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(pressed_bg))
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_text_field = None;
                this.default_save_dropdown_open = !this.default_save_dropdown_open;
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, _, _| bounds_capture.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(
                div()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(TEXT_CONTROL))
                    .line_height(px(LINE_HEIGHT_CONTROL))
                    .text_color(t.text_primary)
                    .whitespace_nowrap()
                    .child(save_mode_label(self.settings.default_output_mode_kind)),
            )
            .child(icon(Icon::CaretDown, 13.0, t.text_secondary));

        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tab_heading(
                t,
                "Defaults",
                "Applies to new sessions (never overwrites active workspace edits).",
            ))
            // Group 1: Compression
            .child(section_group_heading(t, "COMPRESSION"))
            .child(setting_row(
                t,
                "Default Output Format",
                None,
                div().w(px(270.)).child(raised_segmented_control(
                    t,
                    "set-seg-def-fmt",
                    self.anim_state("set-seg-def-fmt", fmt_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-def-fmt-orig",
                            label: "Original",
                            selected: self.settings.default_output_format
                                == OutputFormat::KeepOriginal,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_output_format {
                                    OutputFormat::KeepOriginal => 0,
                                    OutputFormat::Jpeg => 1,
                                    OutputFormat::Png => 2,
                                    OutputFormat::Webp => 3,
                                };
                                this.record_anim("set-seg-def-fmt", from, 0);
                                this.settings.default_output_format = OutputFormat::KeepOriginal;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-fmt-jpeg",
                            label: "JPEG",
                            selected: self.settings.default_output_format == OutputFormat::Jpeg,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_output_format {
                                    OutputFormat::KeepOriginal => 0,
                                    OutputFormat::Jpeg => 1,
                                    OutputFormat::Png => 2,
                                    OutputFormat::Webp => 3,
                                };
                                this.record_anim("set-seg-def-fmt", from, 1);
                                this.settings.default_output_format = OutputFormat::Jpeg;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-fmt-png",
                            label: "PNG",
                            selected: self.settings.default_output_format == OutputFormat::Png,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_output_format {
                                    OutputFormat::KeepOriginal => 0,
                                    OutputFormat::Jpeg => 1,
                                    OutputFormat::Png => 2,
                                    OutputFormat::Webp => 3,
                                };
                                this.record_anim("set-seg-def-fmt", from, 2);
                                this.settings.default_output_format = OutputFormat::Png;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-fmt-webp",
                            label: "WebP",
                            selected: self.settings.default_output_format == OutputFormat::Webp,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_output_format {
                                    OutputFormat::KeepOriginal => 0,
                                    OutputFormat::Jpeg => 1,
                                    OutputFormat::Png => 2,
                                    OutputFormat::Webp => 3,
                                };
                                this.record_anim("set-seg-def-fmt", from, 3);
                                this.settings.default_output_format = OutputFormat::Webp;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            .child(hairline(t))
            .child(setting_row(
                t,
                "Default Preset",
                None,
                div().w(px(270.)).child(raised_segmented_control(
                    t,
                    "set-seg-def-preset",
                    self.anim_state("set-seg-def-preset", preset_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-def-preset-quality",
                            label: "Quality",
                            selected: self.settings.default_preset == CompressionPreset::Quality,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_preset {
                                    CompressionPreset::Quality => 0,
                                    CompressionPreset::Balanced => 1,
                                    CompressionPreset::Smallest => 2,
                                    CompressionPreset::Custom => 3,
                                };
                                this.record_anim("set-seg-def-preset", from, 0);
                                this.settings.default_preset = CompressionPreset::Quality;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-preset-balanced",
                            label: "Balanced",
                            selected: self.settings.default_preset == CompressionPreset::Balanced,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_preset {
                                    CompressionPreset::Quality => 0,
                                    CompressionPreset::Balanced => 1,
                                    CompressionPreset::Smallest => 2,
                                    CompressionPreset::Custom => 3,
                                };
                                this.record_anim("set-seg-def-preset", from, 1);
                                this.settings.default_preset = CompressionPreset::Balanced;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-preset-smallest",
                            label: "Smallest",
                            selected: self.settings.default_preset == CompressionPreset::Smallest,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_preset {
                                    CompressionPreset::Quality => 0,
                                    CompressionPreset::Balanced => 1,
                                    CompressionPreset::Smallest => 2,
                                    CompressionPreset::Custom => 3,
                                };
                                this.record_anim("set-seg-def-preset", from, 2);
                                this.settings.default_preset = CompressionPreset::Smallest;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-preset-custom",
                            label: "Custom",
                            selected: self.settings.default_preset == CompressionPreset::Custom,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_preset {
                                    CompressionPreset::Quality => 0,
                                    CompressionPreset::Balanced => 1,
                                    CompressionPreset::Smallest => 2,
                                    CompressionPreset::Custom => 3,
                                };
                                this.record_anim("set-seg-def-preset", from, 3);
                                this.settings.default_preset = CompressionPreset::Custom;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            // Group 2: Image & Metadata
            .child(
                div()
                    .pt(px(6.))
                    .child(section_group_heading(t, "IMAGE & METADATA")),
            )
            .child(setting_row(
                t,
                "Default Metadata",
                None,
                div().w(px(248.)).child(raised_segmented_control(
                    t,
                    "set-seg-def-meta",
                    self.anim_state("set-seg-def-meta", meta_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-def-meta-gps",
                            label: "Strip GPS",
                            selected: self.settings.default_metadata_mode == MetadataMode::StripGps,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_metadata_mode {
                                    MetadataMode::StripGps => 0,
                                    MetadataMode::StripAll => 1,
                                    MetadataMode::KeepAll => 2,
                                };
                                this.record_anim("set-seg-def-meta", from, 0);
                                this.settings.default_metadata_mode = MetadataMode::StripGps;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-meta-all",
                            label: "Strip All",
                            selected: self.settings.default_metadata_mode == MetadataMode::StripAll,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_metadata_mode {
                                    MetadataMode::StripGps => 0,
                                    MetadataMode::StripAll => 1,
                                    MetadataMode::KeepAll => 2,
                                };
                                this.record_anim("set-seg-def-meta", from, 1);
                                this.settings.default_metadata_mode = MetadataMode::StripAll;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-def-meta-keep",
                            label: "Keep All",
                            selected: self.settings.default_metadata_mode == MetadataMode::KeepAll,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.default_metadata_mode {
                                    MetadataMode::StripGps => 0,
                                    MetadataMode::StripAll => 1,
                                    MetadataMode::KeepAll => 2,
                                };
                                this.record_anim("set-seg-def-meta", from, 2);
                                this.settings.default_metadata_mode = MetadataMode::KeepAll;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            // Group 3: Output
            .child(div().pt(px(6.)).child(section_group_heading(t, "OUTPUT")))
            .child(setting_row(t, "Default Save Mode", None, save_dropdown));

        match visible_default_save_field(self.settings.default_output_mode_kind) {
            Some(DefaultSaveField::Subfolder) => {
                col = col.child(hairline(t)).child(setting_row(
                    t,
                    "Default Subfolder",
                    None,
                    div().w(px(196.)).child(
                        inline_text_field(
                            t,
                            "set-def-subfolder",
                            &self.settings.default_subfolder_name,
                            "Squozi",
                            self.active_text_field == Some(SettingsTextField::DefaultSubfolder),
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.active_text_field = Some(SettingsTextField::DefaultSubfolder);
                            this.default_save_dropdown_open = false;
                            window.focus(&this.focus_root, cx);
                            cx.notify();
                        })),
                    ),
                ));
            }
            Some(DefaultSaveField::Suffix) => {
                col = col.child(hairline(t)).child(setting_row(
                    t,
                    "Default Suffix",
                    None,
                    div().w(px(196.)).child(
                        inline_text_field(
                            t,
                            "set-def-suffix",
                            &self.settings.default_suffix,
                            "-squozi",
                            self.active_text_field == Some(SettingsTextField::DefaultSuffix),
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.active_text_field = Some(SettingsTextField::DefaultSuffix);
                            this.default_save_dropdown_open = false;
                            window.focus(&this.focus_root, cx);
                            cx.notify();
                        })),
                    ),
                ));
            }
            Some(DefaultSaveField::CustomFolder) => {
                let path_label = self
                    .settings
                    .default_custom_folder
                    .as_deref()
                    .map(folder_display)
                    .unwrap_or_else(|| "No folder selected".to_string());
                let has_path = self.settings.default_custom_folder.is_some();
                col = col.child(hairline(t)).child(setting_row(
                    t,
                    "Default Custom Folder",
                    None,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .w(px(270.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(28.))
                                .px(px(8.))
                                .rounded(px(RADIUS_CONTROL))
                                .bg(t.surface_control)
                                .border_1()
                                .border_color(t.border_control)
                                .flex()
                                .items_center()
                                .font_family(FONT_UI)
                                .text_size(px(TEXT_CONTROL))
                                .text_color(if has_path {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(path_label),
                        )
                        .child(
                            button(
                                t,
                                "set-def-browse-folder",
                                ButtonKind::Secondary,
                                Some(Icon::FolderOpen),
                                Some("Browse".into()),
                                None,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_default_custom_folder(cx);
                            })),
                        ),
                ));
            }
            None => {
                col = col.child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(TEXT_CONTROL))
                        .line_height(px(LINE_HEIGHT_CONTROL))
                        .text_color(t.text_muted)
                        .child("Overwrite mode always confirms before replacing and moves originals to the Windows Recycle Bin."),
                );
            }
        }

        col.into_any_element()
    }

    #[inline(never)]
    fn render_output_safety_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let heic_idx = match self.settings.fallbacks.heic {
            TargetFormat::Jpeg => 0,
            TargetFormat::Png => 1,
            TargetFormat::Webp => 2,
        };
        let bmp_idx = match self.settings.fallbacks.bmp {
            TargetFormat::Png => 0,
            TargetFormat::Jpeg => 1,
            TargetFormat::Webp => 2,
        };
        let preserve = self.settings.preserve_folder_structure;
        let policy_idx =
            usize::from(self.settings.existing_file_policy == ExistingFilePolicy::SkipExisting);

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tab_heading(
                t,
                "Output & Safety",
                "Format fallbacks, collision handling, and file protection.",
            ))
            .child(setting_row(
                t,
                "HEIC / HEIF Fallback",
                Some("Target format when Output Format is Original."),
                div().w(px(210.)).child(raised_segmented_control(
                    t,
                    "set-seg-fb-heic",
                    self.anim_state("set-seg-fb-heic", heic_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-fb-heic-jpeg",
                            label: "JPEG",
                            selected: self.settings.fallbacks.heic == TargetFormat::Jpeg,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.fallbacks.heic {
                                    TargetFormat::Jpeg => 0,
                                    TargetFormat::Png => 1,
                                    TargetFormat::Webp => 2,
                                };
                                this.record_anim("set-seg-fb-heic", from, 0);
                                this.settings.fallbacks.heic = TargetFormat::Jpeg;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-fb-heic-png",
                            label: "PNG",
                            selected: self.settings.fallbacks.heic == TargetFormat::Png,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.fallbacks.heic {
                                    TargetFormat::Jpeg => 0,
                                    TargetFormat::Png => 1,
                                    TargetFormat::Webp => 2,
                                };
                                this.record_anim("set-seg-fb-heic", from, 1);
                                this.settings.fallbacks.heic = TargetFormat::Png;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-fb-heic-webp",
                            label: "WebP",
                            selected: self.settings.fallbacks.heic == TargetFormat::Webp,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.fallbacks.heic {
                                    TargetFormat::Jpeg => 0,
                                    TargetFormat::Png => 1,
                                    TargetFormat::Webp => 2,
                                };
                                this.record_anim("set-seg-fb-heic", from, 2);
                                this.settings.fallbacks.heic = TargetFormat::Webp;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            .child(hairline(t))
            .child(setting_row(
                t,
                "BMP Fallback",
                Some("Target format when Output Format is Original."),
                div().w(px(210.)).child(raised_segmented_control(
                    t,
                    "set-seg-fb-bmp",
                    self.anim_state("set-seg-fb-bmp", bmp_idx),
                    vec![
                        SegmentOptionItem {
                            id: "set-fb-bmp-png",
                            label: "PNG",
                            selected: self.settings.fallbacks.bmp == TargetFormat::Png,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.fallbacks.bmp {
                                    TargetFormat::Png => 0,
                                    TargetFormat::Jpeg => 1,
                                    TargetFormat::Webp => 2,
                                };
                                this.record_anim("set-seg-fb-bmp", from, 0);
                                this.settings.fallbacks.bmp = TargetFormat::Png;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-fb-bmp-jpeg",
                            label: "JPEG",
                            selected: self.settings.fallbacks.bmp == TargetFormat::Jpeg,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.fallbacks.bmp {
                                    TargetFormat::Png => 0,
                                    TargetFormat::Jpeg => 1,
                                    TargetFormat::Webp => 2,
                                };
                                this.record_anim("set-seg-fb-bmp", from, 1);
                                this.settings.fallbacks.bmp = TargetFormat::Jpeg;
                                this.commit_settings(cx);
                            }),
                        },
                        SegmentOptionItem {
                            id: "set-fb-bmp-webp",
                            label: "WebP",
                            selected: self.settings.fallbacks.bmp == TargetFormat::Webp,
                            on_click: on_seg_click(cx, |this, cx| {
                                let from = match this.settings.fallbacks.bmp {
                                    TargetFormat::Png => 0,
                                    TargetFormat::Jpeg => 1,
                                    TargetFormat::Webp => 2,
                                };
                                this.record_anim("set-seg-fb-bmp", from, 2);
                                this.settings.fallbacks.bmp = TargetFormat::Webp;
                                this.commit_settings(cx);
                            }),
                        },
                    ],
                )),
            ))
            .child(hairline(t))
            .child(setting_row(
                t,
                "Preserve Folder Structure",
                Some("Keeps nested subfolders when saving to a Custom Folder."),
                toggle_switch_animated(
                    t,
                    "set-preserve-structure",
                    preserve,
                    self.anim_state("set-preserve-structure", usize::from(preserve)),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let from = usize::from(this.settings.preserve_folder_structure);
                    this.settings.preserve_folder_structure =
                        !this.settings.preserve_folder_structure;
                    this.record_anim(
                        "set-preserve-structure",
                        from,
                        usize::from(this.settings.preserve_folder_structure),
                    );
                    this.commit_settings(cx);
                })),
            ))
            .child(hairline(t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(setting_row(
                        t,
                        "Existing File Behavior",
                        Some("Applies to Subfolder, Suffix, and Custom Folder modes."),
                        div().w(px(262.)).child(raised_segmented_control(
                            t,
                            "set-seg-existing-policy",
                            self.anim_state("set-seg-existing-policy", policy_idx),
                            vec![
                                SegmentOptionItem {
                                    id: "set-policy-rename",
                                    label: "Automatically Rename",
                                    selected: self.settings.existing_file_policy
                                        == ExistingFilePolicy::AutoRename,
                                    on_click: on_seg_click(cx, |this, cx| {
                                        let from = usize::from(
                                            this.settings.existing_file_policy
                                                == ExistingFilePolicy::SkipExisting,
                                        );
                                        this.record_anim("set-seg-existing-policy", from, 0);
                                        this.settings.existing_file_policy =
                                            ExistingFilePolicy::AutoRename;
                                        this.commit_settings(cx);
                                    }),
                                },
                                SegmentOptionItem {
                                    id: "set-policy-skip",
                                    label: "Skip Existing Files",
                                    selected: self.settings.existing_file_policy
                                        == ExistingFilePolicy::SkipExisting,
                                    on_click: on_seg_click(cx, |this, cx| {
                                        let from = usize::from(
                                            this.settings.existing_file_policy
                                                == ExistingFilePolicy::SkipExisting,
                                        );
                                        this.record_anim("set-seg-existing-policy", from, 1);
                                        this.settings.existing_file_policy =
                                            ExistingFilePolicy::SkipExisting;
                                        this.commit_settings(cx);
                                    }),
                                },
                            ],
                        )),
                    ))
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(TEXT_MICRO))
                            .line_height(px(LINE_HEIGHT_MICRO))
                            .text_color(t.text_muted)
                            .child("Replacing existing files with confirmation is handled by Overwrite mode (with Recycle Bin protection)."),
                    ),
            )
            .child(hairline(t))
            .child(setting_row(
                t,
                "Overwrite Recycle Bin Protection",
                Some("Always moves originals to the Windows Recycle Bin before replacing; aborts if recycling fails."),
                badge(t, "Always On", t.status_saved, t.status_saved_pill, false, false),
            ))
            .into_any_element()
    }

    #[inline(never)]
    fn render_performance_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let max_workers = max_allowed_workers();
        let recommended = default_batch_workers();
        let current = self.settings.batch_workers.clamp(1, max_workers);
        let cache_summary = format_preview_cache_summary(self.preview_cache_stats);

        let worker_stepper = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(if current <= 1 {
                disabled_button(t, "set-workers-dec", Some(Icon::Minus), None, false)
                    .w(px(28.))
                    .px(px(0.))
            } else {
                button(
                    t,
                    "set-workers-dec",
                    ButtonKind::Secondary,
                    Some(Icon::Minus),
                    None,
                    None,
                )
                .w(px(28.))
                .px(px(0.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.batch_workers =
                        this.settings.batch_workers.saturating_sub(1).max(1);
                    this.commit_settings(cx);
                }))
            })
            .child(
                div()
                    .w(px(32.))
                    .text_center()
                    .font_family(FONT_NUM)
                    .font_features(tabular_nums())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(TEXT_BODY))
                    .text_color(t.text_primary)
                    .child(format!("{current}")),
            )
            .child(if current >= max_workers {
                disabled_button(t, "set-workers-inc", Some(Icon::Plus), None, false)
                    .w(px(28.))
                    .px(px(0.))
            } else {
                button(
                    t,
                    "set-workers-inc",
                    ButtonKind::Secondary,
                    Some(Icon::Plus),
                    None,
                    None,
                )
                .w(px(28.))
                .px(px(0.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.batch_workers =
                        (this.settings.batch_workers + 1).min(max_workers);
                    this.commit_settings(cx);
                }))
            });

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tab_heading(
                t,
                "Performance",
                "Batch parallelism and Live Preview memory management.",
            ))
            .child(setting_row(
                t,
                "Batch Worker Threads",
                Some(&format!(
                    "Dedicated batch threads (1–{max_workers}; recommended {recommended}). Applies on next batch."
                )),
                worker_stepper,
            ))
            .child(hairline(t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(field_label(t, "Live Preview RAM Cache"))
                                    .child(badge(
                                        t,
                                        cache_summary,
                                        t.text_primary,
                                        t.surface_subtle,
                                        true,
                                        true,
                                    )),
                            )
                            .child(row_caption(
                                t,
                                "Keeps up to 3 decoded images in RAM and automatically evicts older entries under memory pressure.",
                            )),
                    )
                    .child(
                        button(
                            t,
                            "set-clear-preview-cache",
                            ButtonKind::Secondary,
                            Some(Icon::Trash),
                            Some("Clear Preview Cache".into()),
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clear_preview_cache(cx);
                        })),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_about_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let version = env!("CARGO_PKG_VERSION");
        let os_label = self.os_env.display_os_label();
        let auto_check = self.settings.auto_check_updates;

        let logo_el = match &self.app_logo {
            Some(logo) => img(logo.clone())
                .size(px(40.))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size(px(40.))
                .rounded(px(10.))
                .bg(t.cta_fill)
                .into_any_element(),
        };

        let link_hover = t.accent_core;
        let about_link = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .font_family(FONT_UI)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.text_muted)
                .cursor_pointer()
                .hover(move |s| s.text_color(link_hover))
                .child(label)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(logo_el)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(TEXT_DISPLAY))
                                    .line_height(px(LINE_HEIGHT_DISPLAY))
                                    .text_color(t.text_primary)
                                    .child("Squozi"),
                            )
                            .child(row_caption(
                                t,
                                "Offline-first Windows desktop image compressor.",
                            )),
                    ),
            )
            .child(hairline(t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(about_kv_row(t, "Version", version, true))
                    .child(about_kv_row(t, "License", "MIT", false))
                    .child(about_kv_row(t, "Platform", &os_label, false)),
            )
            .child(hairline(t))
            .child(setting_row(
                t,
                "Auto-check for updates",
                Some(
                    "Silently checks GitHub Releases on startup; never interrupts active batches.",
                ),
                toggle_switch_animated(
                    t,
                    "set-auto-updates",
                    auto_check,
                    self.anim_state("set-auto-updates", usize::from(auto_check)),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let from = usize::from(this.settings.auto_check_updates);
                    this.settings.auto_check_updates = !this.settings.auto_check_updates;
                    this.record_anim(
                        "set-auto-updates",
                        from,
                        usize::from(this.settings.auto_check_updates),
                    );
                    this.commit_settings(cx);
                })),
            ))
            .child(self.render_update_action_area(t, cx))
            .child(hairline(t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.))
                    .pt(px(2.))
                    .child(
                        about_link("about-link-github", "GitHub Repository").on_click(cx.listener(
                            |_, _, _, cx| {
                                cx.open_url(GITHUB_REPO_URL);
                            },
                        )),
                    )
                    .child(about_link("about-link-releases", "Release Notes").on_click(
                        cx.listener(|_, _, _, cx| {
                            cx.open_url(GITHUB_RELEASES_URL);
                        }),
                    ))
                    .child(
                        about_link(
                            "about-link-licenses",
                            "Third-party Licenses / Acknowledgements",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.licenses_modal_open = true;
                            cx.notify();
                        })),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_update_action_area(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match &self.update_status {
            UpdateStatus::Idle | UpdateStatus::UpToDate | UpdateStatus::Error(_) => {
                let is_up_to_date = matches!(self.update_status, UpdateStatus::UpToDate);
                let (caption, caption_color) = match &self.update_status {
                    UpdateStatus::UpToDate => (
                        Some("You're running the latest version of Squozi.".to_string()),
                        t.text_secondary,
                    ),
                    UpdateStatus::Error(err) => (Some(err.clone()), t.status_error),
                    _ => (
                        Some("Check for newer Squozi releases anytime.".to_string()),
                        t.text_muted,
                    ),
                };

                let mut action_row = div().flex().flex_row().items_center().gap(px(10.)).child(
                    button(
                        t,
                        "about-check-updates",
                        ButtonKind::Secondary,
                        None,
                        Some("Check for Updates".into()),
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.trigger_check_for_updates(cx);
                    })),
                );
                if is_up_to_date {
                    action_row = action_row.child(badge(
                        t,
                        "Up to date",
                        t.status_saved,
                        t.status_saved_pill,
                        false,
                        false,
                    ));
                }

                let mut col = div().flex().flex_col().gap(px(8.)).child(action_row);
                if let Some(msg) = caption {
                    col = col.child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(px(LINE_HEIGHT_CONTROL))
                            .text_color(caption_color)
                            .child(msg),
                    );
                }
                col.into_any_element()
            }
            UpdateStatus::Checking => {
                // Only mount the repeating spinner animation while Checking (zero idle GPU usage;
                // GPUI's with_animation automatically respects reduce_motion).
                let spinner = icon(Icon::SpinnerRing, 14.0, t.accent_core).with_animation(
                    "about-update-spinner",
                    Animation::new(Duration::from_millis(850)).repeat(),
                    move |svg_el, delta| {
                        svg_el.with_transformation(Transformation::rotate(radians(
                            delta * std::f32::consts::TAU,
                        )))
                    },
                );
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(disabled_button(
                                t,
                                "about-checking-updates",
                                None,
                                Some("Checking...".into()),
                                false,
                            ))
                            .child(spinner),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(px(LINE_HEIGHT_CONTROL))
                            .text_color(t.text_muted)
                            .child("Checking GitHub Releases for a newer version..."),
                    )
                    .into_any_element()
            }
            UpdateStatus::UpdateAvailable {
                version,
                release_notes,
            } => {
                let mut col = div().flex().flex_col().gap(px(8.)).child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_NUM)
                                .font_features(tabular_nums())
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(TEXT_BODY))
                                .text_color(t.text_primary)
                                .child(format!("Version {version} available")),
                        )
                        .child(
                            button(
                                t,
                                "about-download-update",
                                ButtonKind::Primary,
                                None,
                                Some("Download Update".into()),
                                None,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.trigger_download_update(cx);
                            })),
                        ),
                );
                if let Some(notes) = release_notes {
                    let preview: String = notes.chars().take(180).collect();
                    col = col.child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(px(LINE_HEIGHT_CONTROL))
                            .text_color(t.text_secondary)
                            .child(preview),
                    );
                }
                col.into_any_element()
            }
            UpdateStatus::Downloading { version, progress } => {
                let pct = (*progress).min(100);
                let fill_ratio = f32::from(pct) / 100.0;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(FONT_NUM)
                            .font_features(tabular_nums())
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(TEXT_CONTROL))
                            .text_color(t.text_primary)
                            .child(format!("Downloading {version} · {pct}%")),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(t.surface_control)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(fill_ratio))
                                    .rounded_full()
                                    .bg(t.accent_core),
                            ),
                    )
                    .into_any_element()
            }
            UpdateStatus::ReadyToRestart { version } => {
                let can_restart = can_restart_for_update(&self.update_status, self.batch_running);
                let action_btn = if can_restart {
                    button(
                        t,
                        "about-restart-update",
                        ButtonKind::Primary,
                        None,
                        Some("Restart & Update".into()),
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.trigger_restart_and_update(cx);
                    }))
                    .into_any_element()
                } else {
                    disabled_button(
                        t,
                        "about-restart-update-blocked",
                        None,
                        Some("Restart & Update".into()),
                        true,
                    )
                    .into_any_element()
                };

                let mut col = div().flex().flex_col().gap(px(8.)).child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_NUM)
                                .font_features(tabular_nums())
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(TEXT_BODY))
                                .text_color(t.text_primary)
                                .child(format!("Version {version} ready to install")),
                        )
                        .child(action_btn),
                );
                if !can_restart {
                    col = col.child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(px(LINE_HEIGHT_CONTROL))
                            .text_color(t.status_warning)
                            .child("Wait for batch compression to finish before restarting"),
                    );
                }
                col.into_any_element()
            }
            UpdateStatus::NotInstalled => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(disabled_button(
                    t,
                    "about-check-updates-disabled",
                    None,
                    Some("Check for Updates".into()),
                    false,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .line_height(px(LINE_HEIGHT_CONTROL))
                        .text_color(t.text_muted)
                        .child("Running standalone build — auto-update requires Velopack install"),
                )
                .into_any_element(),
        }
    }
}

fn render_settings_top_bar(t: &Theme) -> Div {
    let close_hover = Rgba::new(
        0xE8 as f32 / 255.0,
        0x11 as f32 / 255.0,
        0x23 as f32 / 255.0,
        1.0,
    );
    let close_pressed = Rgba::new(
        0xC4 as f32 / 255.0,
        0x2B as f32 / 255.0,
        0x1C as f32 / 255.0,
        1.0,
    );
    let white = Rgba::new(1.0, 1.0, 1.0, 1.0);

    div()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(TOP_BAR_HEIGHT))
        .flex_none()
        .bg(t.surface_opaque)
        .child(
            div()
                .flex_1()
                .h_full()
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .window_control_area(WindowControlArea::Drag)
                .child(icon(Icon::Gear, 15.0, t.text_secondary))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(TEXT_BODY))
                        .line_height(px(LINE_HEIGHT_BODY))
                        .text_color(t.text_primary)
                        .child("Settings"),
                ),
        )
        .child(
            div()
                .id("settings-cap-close")
                .group("settings-cap-close")
                .window_control_area(WindowControlArea::Close)
                .flex()
                .items_center()
                .justify_center()
                .w(px(44.))
                .h_full()
                .bg(transparent())
                .hover(move |s| s.bg(close_hover))
                .active(move |s| s.bg(close_pressed))
                .child(
                    icon(Icon::Close, 14.0, t.text_primary)
                        .group_hover("settings-cap-close", move |s| s.text_color(white)),
                ),
        )
}

/// Renders Layer 2: Floating Glass Sidebar matching the active `SurfaceStyle`, with the subtle
/// bottom-left ambient tint painted *beneath* `.backdrop_blur(...)` + sheen.
fn render_settings_sidebar(
    t: &Theme,
    sidebar_ambient: Option<Arc<RenderImage>>,
    active_tab: SettingsTab,
    cx: &mut Context<SettingsView>,
) -> Div {
    let radius = px(RADIUS_CARD);
    let effective = t.effective_glass && sidebar_ambient.is_some();
    let hover = t.surface_hover;

    let mut nav_items = div()
        .relative()
        .size_full()
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(3.));

    for (idx, (tab, label, glyph)) in SettingsTab::ALL.into_iter().enumerate() {
        let selected = tab == active_tab;
        let icon_color = if selected {
            t.accent_core
        } else {
            t.text_secondary
        };
        nav_items = nav_items.child(
            div()
                .id(("settings-tab", idx))
                .h(px(32.))
                .px(px(10.))
                .rounded(px(RADIUS_CONTROL))
                .border(px(FOCUS_RING_PX))
                .border_color(if selected {
                    t.accent_border_tint
                } else {
                    transparent()
                })
                .bg(if selected {
                    t.accent_soft_tint
                } else {
                    transparent()
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(9.))
                .font_family(FONT_UI)
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_size(px(TEXT_BODY))
                .line_height(px(LINE_HEIGHT_BODY))
                .text_color(if selected {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .cursor_pointer()
                .hover(move |s| if selected { s } else { s.bg(hover) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = tab;
                    this.active_text_field = None;
                    this.confirm_reset_open = false;
                    this.default_save_dropdown_open = false;
                    cx.notify();
                }))
                .child(icon(glyph, 15.0, icon_color))
                .child(label),
        );
    }

    let mut body = div()
        .relative()
        .size_full()
        .rounded(radius)
        .rounded_smoothing(CARD_SMOOTHING)
        .overflow_hidden();

    if let Some(ambient_img) = sidebar_ambient
        && effective
    {
        // Paint bottom-left ambient backdrop FIRST, then diffuse it with `.backdrop_blur(...)`
        // + sheen (zero `.opacity(< 1.0)` on any blur ancestor).
        body = body
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let _ = window.paint_image(
                            bounds,
                            layer0_image_bounds(bounds.size),
                            Corners::all(radius),
                            CARD_SMOOTHING,
                            ambient_img.clone(),
                            0,
                            false,
                        );
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .rounded_smoothing(CARD_SMOOTHING)
                    .backdrop_blur(px(t.card_blur()))
                    .bg(t.sheen()),
            );
    } else {
        body = body.bg(t.surface_subtle);
    }

    body = body.child(nav_items);

    div()
        .relative()
        .size_full()
        .rounded(radius)
        .rounded_smoothing(CARD_SMOOTHING)
        .shadow(vec![
            BoxShadow::new(px(0.), px(4.), t.shadow_lift).blur_radius(px(14.)),
            BoxShadow::new(px(0.), px(1.), t.shadow_contact).blur_radius(px(3.)),
        ])
        .child(body)
        // Pointer-transparent rim overlay (no id/listeners).
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .rounded_smoothing(CARD_SMOOTHING)
                .border(px(if effective { 1.5 } else { 1.0 }))
                .border_color(if effective {
                    t.glass_rim
                } else {
                    t.border_hairline
                }),
        )
}

fn render_default_save_dropdown_menu(
    t: &Theme,
    active_kind: OutputModeKind,
    trigger_bounds: Bounds<Pixels>,
    viewport: Size<Pixels>,
    cx: &mut Context<SettingsView>,
) -> gpui::Stateful<Div> {
    let menu_h = 4.0 * 30.0 + 10.0;
    let menu_w = f32::from(trigger_bounds.size.width).max(196.0);
    let left_x = f32::from(trigger_bounds.origin.x);
    let below_y = f32::from(trigger_bounds.bottom()) + 4.0;
    let vp_h = f32::from(viewport.height);
    let top_y = if below_y + menu_h + 8.0 <= vp_h {
        below_y
    } else {
        (f32::from(trigger_bounds.origin.y) - menu_h - 4.0).max(8.0)
    };

    let modes = [
        (OutputModeKind::Subfolder, "set-def-save-opt-subfolder"),
        (OutputModeKind::Suffix, "set-def-save-opt-suffix"),
        (OutputModeKind::CustomFolder, "set-def-save-opt-custom"),
        (OutputModeKind::Overwrite, "set-def-save-opt-overwrite"),
    ];

    let mut menu = div()
        .id("set-def-save-dropdown-menu")
        .absolute()
        .left(px(left_x))
        .top(px(top_y))
        .w(px(menu_w))
        .p(px(4.))
        .rounded(px(RADIUS_CONTROL))
        .bg(t.surface_opaque)
        .border_1()
        .border_color(t.border_control)
        .shadow(vec![
            BoxShadow::new(px(0.), px(8.), Rgba::new(0.0, 0.0, 0.0, 0.24)).blur_radius(px(20.)),
        ])
        .flex()
        .flex_col()
        .gap(px(2.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    for (kind, id) in modes {
        let selected = kind == active_kind;
        let hover = t.surface_hover;
        let mut row = div()
            .id(id)
            .w_full()
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(if selected {
                t.accent_soft_tint
            } else {
                transparent()
            })
            .font_family(FONT_UI)
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_size(px(TEXT_CONTROL))
            .line_height(px(LINE_HEIGHT_CONTROL))
            .text_color(if selected {
                t.text_primary
            } else {
                t.text_secondary
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.default_output_mode_kind = kind;
                this.default_save_dropdown_open = false;
                this.active_text_field = None;
                this.commit_settings(cx);
            }))
            .child(save_mode_label(kind));
        if selected {
            row = row.child(div().size(px(6.)).rounded_full().bg(t.accent_core));
        } else {
            row = row.hover(move |s| s.bg(hover));
        }
        menu = menu.child(row);
    }

    div()
        .id("set-def-save-dropdown-backdrop")
        .absolute()
        .inset_0()
        .size_full()
        .bg(transparent())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.default_save_dropdown_open = false;
                cx.notify();
                cx.stop_propagation();
            }),
        )
        .child(menu)
}

fn render_licenses_modal(t: &Theme, cx: &mut Context<SettingsView>) -> gpui::Stateful<Div> {
    let mut list = div()
        .id("licenses-modal-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(8.))
        .pr(px(4.));

    for (name, license, desc) in THIRD_PARTY_LICENSES {
        list = list.child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .pb(px(8.))
                .border_b_1()
                .border_color(t.border_hairline)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(TEXT_CONTROL))
                                .line_height(px(LINE_HEIGHT_CONTROL))
                                .text_color(t.text_primary)
                                .child(*name),
                        )
                        .child(badge(
                            t,
                            *license,
                            t.text_secondary,
                            t.surface_subtle,
                            true,
                            false,
                        )),
                )
                .child(row_caption(t, desc)),
        );
    }

    let modal = div()
        .id("licenses-modal-card")
        .w(px(500.))
        .h(px(390.))
        .p(px(18.))
        .rounded(px(RADIUS_CARD))
        .bg(t.surface_opaque)
        .border_1()
        .border_color(t.border_control)
        .shadow(vec![
            BoxShadow::new(px(0.), px(14.), Rgba::new(0.0, 0.0, 0.0, 0.36)).blur_radius(px(32.)),
        ])
        .flex()
        .flex_col()
        .gap(px(12.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(TEXT_SECTION))
                        .line_height(px(LINE_HEIGHT_SECTION))
                        .text_color(t.text_primary)
                        .child("Third-party Licenses & Acknowledgements"),
                )
                .child(
                    button(
                        t,
                        "licenses-modal-close",
                        ButtonKind::Ghost,
                        Some(Icon::Close),
                        None,
                        None,
                    )
                    .w(px(28.))
                    .px(px(0.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.licenses_modal_open = false;
                        cx.notify();
                    })),
                ),
        )
        .child(list)
        .child(
            div().flex().flex_row().justify_end().child(
                button(
                    t,
                    "licenses-modal-done",
                    ButtonKind::Secondary,
                    None,
                    Some("Close".into()),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.licenses_modal_open = false;
                    cx.notify();
                })),
            ),
        );

    div()
        .id("licenses-modal-backdrop")
        .absolute()
        .inset_0()
        .size_full()
        .bg(Rgba::new(0.0, 0.0, 0.0, 0.42))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.licenses_modal_open = false;
                cx.notify();
                cx.stop_propagation();
            }),
        )
        .child(modal)
}

fn tab_heading(t: &Theme, title: &'static str, subtitle: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .pb(px(4.))
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(TEXT_SECTION))
                .line_height(px(LINE_HEIGHT_SECTION))
                .text_color(t.text_primary)
                .child(title),
        )
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.text_muted)
                .child(subtitle),
        )
}

fn section_group_heading(t: &Theme, title: &'static str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(TEXT_MICRO))
        .line_height(px(LINE_HEIGHT_MICRO))
        .text_color(t.text_muted)
        .child(title)
}

fn field_label(t: &Theme, label: &'static str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_BODY))
        .line_height(px(LINE_HEIGHT_BODY))
        .text_color(t.text_primary)
        .child(label)
}

fn row_caption(t: &Theme, text: &str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::NORMAL)
        .text_size(px(TEXT_CONTROL))
        .line_height(px(LINE_HEIGHT_CONTROL))
        .text_color(t.text_muted)
        .child(text.to_string())
}

fn setting_row(
    t: &Theme,
    label: &'static str,
    caption: Option<&str>,
    control: impl IntoElement,
) -> Div {
    setting_row_muted(t, label, caption, false, control)
}

fn setting_row_muted(
    t: &Theme,
    label: &'static str,
    caption: Option<&str>,
    muted: bool,
    control: impl IntoElement,
) -> Div {
    let mut left = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(TEXT_BODY))
                .line_height(px(LINE_HEIGHT_BODY))
                .text_color(if muted { t.text_muted } else { t.text_primary })
                .child(label),
        );
    if let Some(desc) = caption {
        left = left.child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(if muted {
                    with_alpha(t.text_muted, 0.72)
                } else {
                    t.text_muted
                })
                .child(desc.to_string()),
        );
    }

    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .child(left)
        .child(div().flex_none().child(control))
}

fn about_kv_row(t: &Theme, key: &'static str, val: &str, numeric: bool) -> Div {
    let mut val_el = div()
        .text_size(px(TEXT_CONTROL))
        .line_height(px(LINE_HEIGHT_CONTROL))
        .text_color(t.text_primary)
        .child(val.to_string());
    val_el = if numeric {
        val_el.font_family(FONT_NUM).font_features(tabular_nums())
    } else {
        val_el.font_family(FONT_UI)
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.text_muted)
                .child(key),
        )
        .child(val_el)
}

fn folder_display(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use squozi_core::CompressionSettings;

    #[test]
    fn option_1_new_session_defaults_do_not_hijack_active_session_controls() {
        let mut active_compression = CompressionSettings {
            output_format: OutputFormat::Webp,
            ..CompressionSettings::default()
        };
        active_compression.apply_preset(CompressionPreset::Smallest);

        let updated = AppSettings {
            default_output_format: OutputFormat::Jpeg,
            default_preset: CompressionPreset::Quality,
            default_metadata_mode: MetadataMode::KeepAll,
            ..AppSettings::default()
        };

        // Live-applied settings only sync fallbacks; active session format/preset stay untouched.
        active_compression.fallbacks = updated.fallbacks;
        assert_eq!(active_compression.output_format, OutputFormat::Webp);
        assert_eq!(active_compression.preset, CompressionPreset::Smallest);
        assert_eq!(active_compression.metadata_mode, MetadataMode::StripGps);
    }

    #[test]
    fn solid_surface_disables_ambient_and_canvas_tone_controls() {
        assert!(!surface_disables_ambient_controls(
            SurfaceStyle::Transparent
        ));
        assert!(!surface_disables_ambient_controls(SurfaceStyle::Frosted));
        assert!(surface_disables_ambient_controls(SurfaceStyle::Solid));
    }

    #[test]
    fn defaults_tab_conditional_visibility_matches_save_mode() {
        assert_eq!(
            visible_default_save_field(OutputModeKind::Subfolder),
            Some(DefaultSaveField::Subfolder)
        );
        assert_eq!(
            visible_default_save_field(OutputModeKind::Suffix),
            Some(DefaultSaveField::Suffix)
        );
        assert_eq!(
            visible_default_save_field(OutputModeKind::CustomFolder),
            Some(DefaultSaveField::CustomFolder)
        );
        assert_eq!(visible_default_save_field(OutputModeKind::Overwrite), None);
    }

    #[test]
    fn preview_cache_summary_formats_empty_and_populated_states() {
        assert_eq!(
            format_preview_cache_summary(PreviewCacheStats {
                total_bytes: 0,
                entry_count: 0,
            }),
            "0 B · Empty"
        );
        assert_eq!(
            format_preview_cache_summary(PreviewCacheStats {
                total_bytes: 1_048_576,
                entry_count: 1,
            }),
            "1.00 MB · 1 image"
        );
        assert_eq!(
            format_preview_cache_summary(PreviewCacheStats {
                total_bytes: 26_004_684,
                entry_count: 2,
            }),
            "24.80 MB · 2 images"
        );
    }
}
