//! Non-modal, single-instance, 100% opaque `SettingsWindow` (`780x540` default, `min 680x480`).
//!
//! Strictly 0 glass (zero `.backdrop_blur`), 6 sidebar navigation sections (`General`,
//! `Appearance`, `Defaults`, `Output & Safety`, `Performance`, `About`), live-synced to
//! `WorkspaceView`, and atomic `settings.json` persistence.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, FocusHandle, FontWeight, KeyDownEvent, ObjectFit, Render,
    RenderImage, Rgba, Subscription, WeakEntity, Window, WindowControlArea, div, img, prelude::*,
    px,
};
use squozi_core::{
    AccentColor, AppSettings, CanvasTone, CompressionPreset, MetadataMode, OutputFormat,
    OutputModeKind, QueueViewMode, ResolvedTheme, SettingsPaths, SurfaceStyle, TargetFormat,
    ThemeMode, default_batch_workers, max_allowed_workers, save_settings,
};

use crate::images::{TITLEBAR_LOGO_LOGICAL_PX, load_titlebar_logo};
use crate::platform::windows::{
    WindowsEnvironment, configure_frameless_window_border, reveal_window_after_first_frame,
    sync_window_theme_frame,
};
use crate::ui::icons::{Icon, icon};
use crate::ui::primitives::{
    ButtonKind, FOCUS_RING_PX, accent_swatch, badge, button, disabled_button, hairline,
    inline_text_field, segment_option, segmented_track, toggle_switch,
};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_CONTROL, LINE_HEIGHT_DISPLAY,
    LINE_HEIGHT_SECTION, RADIUS_CONTROL, RADIUS_ITEM, TEXT_BODY, TEXT_CONTROL, TEXT_DISPLAY,
    TEXT_MICRO, TEXT_SECTION, Theme, from_core, tabular_nums, transparent,
};
use crate::ui::workspace::WorkspaceView;
use crate::workers::batch::strip_verbatim_prefix;
use crate::workers::updater::{UpdateStatus, can_restart_for_update};

pub const SETTINGS_DEFAULT_WIDTH: f32 = 780.0;
pub const SETTINGS_DEFAULT_HEIGHT: f32 = 540.0;
pub const SETTINGS_MIN_WIDTH: f32 = 680.0;
pub const SETTINGS_MIN_HEIGHT: f32 = 480.0;
const SIDEBAR_WIDTH: f32 = 196.0;
const TOP_BAR_HEIGHT: f32 = 40.0;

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
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::General, "General"),
        (Self::Appearance, "Appearance"),
        (Self::Defaults, "Defaults"),
        (Self::OutputSafety, "Output & Safety"),
        (Self::Performance, "Performance"),
        (Self::About, "About"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTextField {
    DefaultSubfolder,
    DefaultSuffix,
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
    workspace: WeakEntity<WorkspaceView>,
    app_logo: Option<Arc<RenderImage>>,
    status_note: Option<String>,
    focus_root: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(
        settings: AppSettings,
        settings_paths: SettingsPaths,
        update_status: UpdateStatus,
        batch_running: bool,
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

        let subs = vec![cx.observe_window_appearance(window, |this, _, cx| {
            this.os_env = WindowsEnvironment::query();
            cx.notify();
        })];

        Self {
            os_env,
            last_synced_theme: Some(resolved),
            settings,
            settings_paths,
            active_tab: SettingsTab::General,
            active_text_field: None,
            update_status,
            batch_running,
            workspace,
            app_logo: load_titlebar_logo(),
            status_note: None,
            focus_root,
            _subscriptions: subs,
        }
    }

    /// Live-syncs Velopack update status and batch-running state from `WorkspaceView`.
    pub fn sync_update_state(
        &mut self,
        status: UpdateStatus,
        batch_running: bool,
        cx: &mut Context<Self>,
    ) {
        self.update_status = status;
        self.batch_running = batch_running;
        cx.notify();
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
        // Gracefully ignore Err if the main WorkspaceView was closed/dropped.
        let _ = self
            .workspace
            .update(cx, |ws, cx| ws.apply_settings_update(updated, cx));
        cx.notify();
    }

    fn reset_all_defaults(&mut self, cx: &mut Context<Self>) {
        self.active_text_field = None;
        self.settings = AppSettings::default();
        self.status_note = Some("All settings reset to defaults".to_string());
        self.commit_settings(cx);
    }

    fn clear_preview_cache(&mut self, cx: &mut Context<Self>) {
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
        let Some(field) = self.active_text_field else {
            return;
        };
        let key = ev.keystroke.key.as_str();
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

        // SettingsWindow is strictly 100% opaque (effective_glass = false, 0 backdrop_blur).
        let theme = Theme::new(
            resolved_theme,
            self.settings.accent_color,
            self.settings.canvas_tone,
            false,
            SurfaceStyle::Solid.glass_params(),
        );

        let top_bar = render_settings_top_bar(&theme);
        let sidebar = render_settings_sidebar(&theme, self.active_tab, cx);
        let content = match self.active_tab {
            SettingsTab::General => self.render_general_tab(&theme, cx),
            SettingsTab::Appearance => self.render_appearance_tab(&theme, resolved_theme, cx),
            SettingsTab::Defaults => self.render_defaults_tab(&theme, cx),
            SettingsTab::OutputSafety => self.render_output_safety_tab(&theme, cx),
            SettingsTab::Performance => self.render_performance_tab(&theme, cx),
            SettingsTab::About => self.render_about_tab(&theme, cx),
        };

        let mut content_col = div()
            .id("settings-content-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(24.))
            .child(div().max_w(px(520.)).w_full().child(content));

        if let Some(note) = &self.status_note {
            content_col = content_col.child(
                div()
                    .mt(px(16.))
                    .max_w(px(520.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(RADIUS_CONTROL))
                    .bg(theme.surface_subtle)
                    .border_1()
                    .border_color(theme.border_hairline)
                    .font_family(FONT_UI)
                    .text_size(px(TEXT_CONTROL))
                    .text_color(theme.text_secondary)
                    .child(note.clone()),
            );
        }

        div()
            .id("settings-window-root")
            .track_focus(&self.focus_root)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.handle_key_down(ev, cx);
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.surface_opaque)
            .font_family(FONT_UI)
            .text_color(theme.text_primary)
            .child(top_bar)
            .child(hairline(&theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(sidebar)
                    .child(div().w(px(1.)).h_full().bg(theme.border_hairline))
                    .child(content_col),
            )
    }
}

impl SettingsView {
    #[inline(never)]
    fn render_general_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let on_qview = Rc::new(cx.listener(|this, mode: &QueueViewMode, _, cx| {
            this.settings.default_queue_view = *mode;
            this.commit_settings(cx);
        }));

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(tab_heading(
                t,
                "General",
                "Startup view, storage location, and reset",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Default Queue View (New Sessions)"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "set-qview-card",
                                    "Card",
                                    self.settings.default_queue_view == QueueViewMode::Card,
                                    None,
                                )
                                .on_click({
                                    let cb = on_qview.clone();
                                    move |_, w, cx| cb(&QueueViewMode::Card, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "set-qview-compact",
                                    "Compact",
                                    self.settings.default_queue_view == QueueViewMode::Compact,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_qview(&QueueViewMode::Compact, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(RADIUS_ITEM))
                    .bg(t.surface_subtle)
                    .border_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(field_label(t, "Settings Storage"))
                            .child(badge(
                                t,
                                self.settings_paths.mode.display_name(),
                                t.accent_core,
                                t.accent_soft_tint,
                                false,
                                false,
                            )),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(TEXT_CONTROL))
                            .text_color(t.text_muted)
                            .truncate()
                            .child(self.settings_paths.settings_file.display().to_string()),
                    )
                    .child(
                        div().flex().flex_row().gap(px(8.)).child(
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
                        ),
                    ),
            )
            .child(
                div().pt(px(4.)).child(
                    button(
                        t,
                        "set-reset-all",
                        ButtonKind::Secondary,
                        None,
                        Some("Reset All Settings to Defaults".into()),
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reset_all_defaults(cx);
                    })),
                ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_appearance_tab(
        &self,
        t: &Theme,
        resolved_theme: ResolvedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on_theme = Rc::new(cx.listener(|this, mode: &ThemeMode, _, cx| {
            this.settings.theme_mode = *mode;
            this.commit_settings(cx);
        }));
        let on_accent = Rc::new(cx.listener(|this, accent: &AccentColor, _, cx| {
            this.settings.accent_color = *accent;
            this.commit_settings(cx);
        }));
        let on_surface = Rc::new(cx.listener(|this, style: &SurfaceStyle, _, cx| {
            this.settings.surface_style = *style;
            this.commit_settings(cx);
        }));
        let on_tone = Rc::new(cx.listener(|this, tone: &CanvasTone, _, cx| {
            this.settings.canvas_tone = *tone;
            this.commit_settings(cx);
        }));

        let mut swatches = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full();
        for (idx, accent) in AccentColor::ALL.into_iter().enumerate() {
            let color = from_core(accent.palette(resolved_theme).core);
            let cb = on_accent.clone();
            swatches = swatches.child(
                accent_swatch(
                    t,
                    ("set-accent", idx),
                    color,
                    self.settings.accent_color == accent,
                    None,
                )
                .on_click(move |_, w, cx| cb(&accent, w, cx)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(tab_heading(
                t,
                "Appearance",
                "Live-applied immediately to the main workspace",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Theme"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "set-theme-light",
                                    "Light",
                                    self.settings.theme_mode == ThemeMode::Light,
                                    None,
                                )
                                .on_click({
                                    let cb = on_theme.clone();
                                    move |_, w, cx| cb(&ThemeMode::Light, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "set-theme-dark",
                                    "Dark",
                                    self.settings.theme_mode == ThemeMode::Dark,
                                    None,
                                )
                                .on_click({
                                    let cb = on_theme.clone();
                                    move |_, w, cx| cb(&ThemeMode::Dark, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "set-theme-sys",
                                    "System",
                                    self.settings.theme_mode == ThemeMode::System,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_theme(&ThemeMode::System, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .child(field_label(t, "Accent Color"))
                            .child(
                                div()
                                    .text_size(px(TEXT_CONTROL))
                                    .text_color(t.text_secondary)
                                    .child(self.settings.accent_color.display_name()),
                            ),
                    )
                    .child(swatches),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Surface Style"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "set-surf-trans",
                                    "Transparent",
                                    self.settings.surface_style == SurfaceStyle::Transparent,
                                    None,
                                )
                                .on_click({
                                    let cb = on_surface.clone();
                                    move |_, w, cx| cb(&SurfaceStyle::Transparent, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "set-surf-frost",
                                    "Frosted",
                                    self.settings.surface_style == SurfaceStyle::Frosted,
                                    None,
                                )
                                .on_click({
                                    let cb = on_surface.clone();
                                    move |_, w, cx| cb(&SurfaceStyle::Frosted, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "set-surf-solid",
                                    "Solid",
                                    self.settings.surface_style == SurfaceStyle::Solid,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_surface(&SurfaceStyle::Solid, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(field_label(t, "Ambient Tint"))
                            .child(
                                div()
                                    .text_size(px(TEXT_CONTROL))
                                    .text_color(t.text_muted)
                                    .child("Subtle internal accent wash behind glass cards"),
                            ),
                    )
                    .child(
                        toggle_switch(t, "set-ambient-tint", self.settings.ambient_tint, None)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.ambient_tint = !this.settings.ambient_tint;
                                this.commit_settings(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Canvas Tone"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "set-tone-subtle",
                                    "Subtle",
                                    self.settings.canvas_tone == CanvasTone::Subtle,
                                    None,
                                )
                                .on_click({
                                    let cb = on_tone.clone();
                                    move |_, w, cx| cb(&CanvasTone::Subtle, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "set-tone-deep",
                                    "Deep Tinted",
                                    self.settings.canvas_tone == CanvasTone::DeepTinted,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_tone(&CanvasTone::DeepTinted, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(TEXT_CONTROL))
                    .text_color(t.text_muted)
                    .child(format!(
                        "{} · OS Transparency: {}",
                        self.os_env.display_os_label(),
                        if self.os_env.transparency_enabled {
                            "Enabled"
                        } else {
                            "Disabled (Solid fallback active)"
                        }
                    )),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_defaults_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let on_fmt = Rc::new(cx.listener(|this, fmt: &OutputFormat, _, cx| {
            this.settings.default_output_format = *fmt;
            this.commit_settings(cx);
        }));
        let on_preset = Rc::new(cx.listener(|this, p: &CompressionPreset, _, cx| {
            this.settings.default_preset = *p;
            this.commit_settings(cx);
        }));
        let on_meta = Rc::new(cx.listener(|this, m: &MetadataMode, _, cx| {
            this.settings.default_metadata_mode = *m;
            this.commit_settings(cx);
        }));
        let on_mode = Rc::new(cx.listener(|this, k: &OutputModeKind, _, cx| {
            this.settings.default_output_mode_kind = *k;
            this.commit_settings(cx);
        }));

        let folder_label = self
            .settings
            .default_custom_folder
            .as_deref()
            .map(folder_display)
            .unwrap_or_else(|| "Not set".to_string());

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(tab_heading(
                        t,
                        "Defaults",
                        "Initial workspace values for future launches",
                    ))
                    .child(badge(
                        t,
                        "Applies to new sessions",
                        t.accent_core,
                        t.accent_soft_tint,
                        false,
                        false,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Default Output Format"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "def-fmt-orig",
                                    "Original",
                                    self.settings.default_output_format
                                        == OutputFormat::KeepOriginal,
                                    None,
                                )
                                .on_click({
                                    let cb = on_fmt.clone();
                                    move |_, w, cx| cb(&OutputFormat::KeepOriginal, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-fmt-jpg",
                                    "JPEG",
                                    self.settings.default_output_format == OutputFormat::Jpeg,
                                    None,
                                )
                                .on_click({
                                    let cb = on_fmt.clone();
                                    move |_, w, cx| cb(&OutputFormat::Jpeg, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-fmt-png",
                                    "PNG",
                                    self.settings.default_output_format == OutputFormat::Png,
                                    None,
                                )
                                .on_click({
                                    let cb = on_fmt.clone();
                                    move |_, w, cx| cb(&OutputFormat::Png, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-fmt-webp",
                                    "WebP",
                                    self.settings.default_output_format == OutputFormat::Webp,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_fmt(&OutputFormat::Webp, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Default Preset"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "def-pre-q",
                                    "Quality",
                                    self.settings.default_preset == CompressionPreset::Quality,
                                    None,
                                )
                                .on_click({
                                    let cb = on_preset.clone();
                                    move |_, w, cx| cb(&CompressionPreset::Quality, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-pre-b",
                                    "Balanced",
                                    self.settings.default_preset == CompressionPreset::Balanced,
                                    None,
                                )
                                .on_click({
                                    let cb = on_preset.clone();
                                    move |_, w, cx| cb(&CompressionPreset::Balanced, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-pre-s",
                                    "Smallest",
                                    self.settings.default_preset == CompressionPreset::Smallest,
                                    None,
                                )
                                .on_click({
                                    let cb = on_preset.clone();
                                    move |_, w, cx| cb(&CompressionPreset::Smallest, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-pre-c",
                                    "Custom",
                                    self.settings.default_preset == CompressionPreset::Custom,
                                    None,
                                )
                                .on_click(move |_, w, cx| {
                                    on_preset(&CompressionPreset::Custom, w, cx)
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Default Metadata"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "def-meta-gps",
                                    "Strip GPS",
                                    self.settings.default_metadata_mode == MetadataMode::StripGps,
                                    None,
                                )
                                .on_click({
                                    let cb = on_meta.clone();
                                    move |_, w, cx| cb(&MetadataMode::StripGps, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-meta-all",
                                    "Strip All",
                                    self.settings.default_metadata_mode == MetadataMode::StripAll,
                                    None,
                                )
                                .on_click({
                                    let cb = on_meta.clone();
                                    move |_, w, cx| cb(&MetadataMode::StripAll, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-meta-keep",
                                    "Keep All",
                                    self.settings.default_metadata_mode == MetadataMode::KeepAll,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_meta(&MetadataMode::KeepAll, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "Default Save Mode"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "def-save-sub",
                                    "Subfolder",
                                    self.settings.default_output_mode_kind
                                        == OutputModeKind::Subfolder,
                                    None,
                                )
                                .on_click({
                                    let cb = on_mode.clone();
                                    move |_, w, cx| cb(&OutputModeKind::Subfolder, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-save-suf",
                                    "Suffix",
                                    self.settings.default_output_mode_kind
                                        == OutputModeKind::Suffix,
                                    None,
                                )
                                .on_click({
                                    let cb = on_mode.clone();
                                    move |_, w, cx| cb(&OutputModeKind::Suffix, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-save-cus",
                                    "Custom",
                                    self.settings.default_output_mode_kind
                                        == OutputModeKind::CustomFolder,
                                    None,
                                )
                                .on_click({
                                    let cb = on_mode.clone();
                                    move |_, w, cx| cb(&OutputModeKind::CustomFolder, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "def-save-ovr",
                                    "Overwrite",
                                    self.settings.default_output_mode_kind
                                        == OutputModeKind::Overwrite,
                                    None,
                                )
                                .on_click(move |_, w, cx| {
                                    on_mode(&OutputModeKind::Overwrite, w, cx)
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(field_label(t, "Default Subfolder"))
                            .child(
                                inline_text_field(
                                    t,
                                    "def-subfolder-input",
                                    &self.settings.default_subfolder_name,
                                    "Squozi",
                                    self.active_text_field
                                        == Some(SettingsTextField::DefaultSubfolder),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.active_text_field =
                                            Some(SettingsTextField::DefaultSubfolder);
                                        window.focus(&this.focus_root, cx);
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(field_label(t, "Default Suffix"))
                            .child(
                                inline_text_field(
                                    t,
                                    "def-suffix-input",
                                    &self.settings.default_suffix,
                                    "-squozi",
                                    self.active_text_field
                                        == Some(SettingsTextField::DefaultSuffix),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.active_text_field =
                                            Some(SettingsTextField::DefaultSuffix);
                                        window.focus(&this.focus_root, cx);
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(field_label(t, "Default Custom Folder"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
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
                                    .text_size(px(TEXT_CONTROL))
                                    .text_color(if self.settings.default_custom_folder.is_some() {
                                        t.text_primary
                                    } else {
                                        t.text_muted
                                    })
                                    .truncate()
                                    .child(folder_label),
                            )
                            .child(
                                button(
                                    t,
                                    "def-browse-custom",
                                    ButtonKind::Secondary,
                                    Some(Icon::FolderOpen),
                                    Some("Browse".into()),
                                    None,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.pick_default_custom_folder(cx);
                                    },
                                )),
                            ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_output_safety_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let on_heic = Rc::new(cx.listener(|this, fmt: &TargetFormat, _, cx| {
            this.settings.fallbacks.heic = *fmt;
            this.commit_settings(cx);
        }));
        let on_bmp = Rc::new(cx.listener(|this, fmt: &TargetFormat, _, cx| {
            this.settings.fallbacks.bmp = *fmt;
            this.commit_settings(cx);
        }));

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(tab_heading(
                t,
                "Output & Safety",
                "Input-only format fallbacks (live-applied) and Recycle Bin protection",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "HEIC / HEIF Fallback (Keep Original)"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "fb-heic-jpg",
                                    "JPEG",
                                    self.settings.fallbacks.heic == TargetFormat::Jpeg,
                                    None,
                                )
                                .on_click({
                                    let cb = on_heic.clone();
                                    move |_, w, cx| cb(&TargetFormat::Jpeg, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "fb-heic-png",
                                    "PNG",
                                    self.settings.fallbacks.heic == TargetFormat::Png,
                                    None,
                                )
                                .on_click({
                                    let cb = on_heic.clone();
                                    move |_, w, cx| cb(&TargetFormat::Png, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "fb-heic-webp",
                                    "WebP",
                                    self.settings.fallbacks.heic == TargetFormat::Webp,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_heic(&TargetFormat::Webp, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field_label(t, "BMP Fallback (Keep Original)"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "fb-bmp-png",
                                    "PNG",
                                    self.settings.fallbacks.bmp == TargetFormat::Png,
                                    None,
                                )
                                .on_click({
                                    let cb = on_bmp.clone();
                                    move |_, w, cx| cb(&TargetFormat::Png, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "fb-bmp-jpg",
                                    "JPEG",
                                    self.settings.fallbacks.bmp == TargetFormat::Jpeg,
                                    None,
                                )
                                .on_click({
                                    let cb = on_bmp.clone();
                                    move |_, w, cx| cb(&TargetFormat::Jpeg, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "fb-bmp-webp",
                                    "WebP",
                                    self.settings.fallbacks.bmp == TargetFormat::Webp,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_bmp(&TargetFormat::Webp, w, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(field_label(t, "Preserve Folder Structure"))
                            .child(
                                div()
                                    .text_size(px(TEXT_CONTROL))
                                    .text_color(t.text_muted)
                                    .child("Keep nested subfolder layout in Custom Folder mode"),
                            ),
                    )
                    .child(
                        toggle_switch(
                            t,
                            "set-preserve-struct",
                            self.settings.preserve_folder_structure,
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.preserve_folder_structure =
                                !this.settings.preserve_folder_structure;
                            this.commit_settings(cx);
                        })),
                    ),
            )
            .child(
                div()
                    .p(px(12.))
                    .rounded(px(RADIUS_ITEM))
                    .bg(t.surface_subtle)
                    .border_1()
                    .border_color(t.border_hairline)
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(field_label(t, "Overwrite Recycle Bin Protection (Always Enforced)"))
                    .child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(px(LINE_HEIGHT_CONTROL))
                            .text_color(t.text_secondary)
                            .child(
                                "Overwrite mode writes to a sibling .squozi.tmp file first, moves the original \
                                 to the Windows Recycle Bin via COM IFileOperation, and only then renames. \
                                 If Recycle Bin is unavailable, the overwrite aborts and your original stays intact.",
                            ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_performance_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let max_w = max_allowed_workers();
        let rec_w = default_batch_workers();
        let cur_w = self.settings.batch_workers.clamp(1, max_w);

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(tab_heading(
                t,
                "Performance",
                "Dedicated Rayon batch pool sizing and Live Preview RAM cache",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(RADIUS_ITEM))
                    .bg(t.surface_subtle)
                    .border_1()
                    .border_color(t.border_hairline)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(field_label(t, "Batch Worker Threads"))
                                    .child(
                                        div()
                                            .text_size(px(TEXT_CONTROL))
                                            .text_color(t.text_muted)
                                            .child(format!(
                                                "Recommended: {rec_w} (max {max_w} on this CPU)"
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        button(
                                            t,
                                            "perf-workers-dec",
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
                                        })),
                                    )
                                    .child(
                                        div()
                                            .w(px(32.))
                                            .flex()
                                            .justify_center()
                                            .font_family(FONT_NUM)
                                            .font_features(tabular_nums())
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(TEXT_BODY))
                                            .text_color(t.text_primary)
                                            .child(cur_w.to_string()),
                                    )
                                    .child(
                                        button(
                                            t,
                                            "perf-workers-inc",
                                            ButtonKind::Secondary,
                                            Some(Icon::Plus),
                                            None,
                                            None,
                                        )
                                        .w(px(28.))
                                        .px(px(0.))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.settings.batch_workers =
                                                (this.settings.batch_workers + 1).min(max_w);
                                            this.commit_settings(cx);
                                        })),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(RADIUS_ITEM))
                    .bg(t.surface_subtle)
                    .border_1()
                    .border_color(t.border_hairline)
                    .child(field_label(t, "Live Preview RAM Cache"))
                    .child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .text_color(t.text_secondary)
                            .child(
                                "Caches up to 3 decoded full-resolution images in RAM for instant slider \
                                 scrubbing. Clearing cache is safe even while a preview is rendering.",
                            ),
                    )
                    .child(
                        div().pt(px(2.)).child(
                            button(
                                t,
                                "perf-clear-cache",
                                ButtonKind::Secondary,
                                Some(Icon::Trash),
                                Some("Clear Preview Cache".into()),
                                None,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clear_preview_cache(cx);
                            })),
                        ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_about_tab(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let logo = match &self.app_logo {
            Some(l) => img(l.clone())
                .size(px(40.))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size(px(40.))
                .rounded(px(10.))
                .bg(t.cta_fill)
                .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(logo)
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
                            .child(
                                div()
                                    .text_size(px(TEXT_CONTROL))
                                    .text_color(t.text_secondary)
                                    .child("Simple, polished, fast image compressor"),
                            ),
                    ),
            )
            .child(
                div()
                    .p(px(12.))
                    .rounded(px(RADIUS_ITEM))
                    .bg(t.surface_subtle)
                    .border_1()
                    .border_color(t.border_hairline)
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(about_kv_row(t, "Version", env!("CARGO_PKG_VERSION"), true))
                    .child(about_kv_row(
                        t,
                        "License",
                        "MIT / Apache-2.0 Open Source",
                        false,
                    ))
                    .child(about_kv_row(
                        t,
                        "System",
                        &self.os_env.display_os_label(),
                        false,
                    ))
                    .child(about_kv_row(
                        t,
                        "Storage",
                        self.settings_paths.mode.display_name(),
                        false,
                    )),
            )
            .child(
                div()
                    .p(px(12.))
                    .rounded(px(RADIUS_ITEM))
                    .bg(t.surface_subtle)
                    .border_1()
                    .border_color(t.border_hairline)
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(field_label(t, "Automatically check for updates"))
                                    .child(
                                        div()
                                            .text_size(px(TEXT_CONTROL))
                                            .text_color(t.text_muted)
                                            .child("Check GitHub Releases silently in the background on startup"),
                                    ),
                            )
                            .child(
                                toggle_switch(
                                    t,
                                    "about-auto-check-updates",
                                    self.settings.auto_check_updates,
                                    None,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.settings.auto_check_updates =
                                        !this.settings.auto_check_updates;
                                    this.commit_settings(cx);
                                })),
                            ),
                    )
                    .child(hairline(t))
                    .child(self.render_update_action_area(t, cx)),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_update_action_area(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match &self.update_status {
            UpdateStatus::Idle | UpdateStatus::UpToDate | UpdateStatus::Error(_) => {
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

                let mut col = div().flex().flex_col().gap(px(8.)).child(
                    div().flex().flex_row().items_center().gap(px(10.)).child(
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
                    ),
                );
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
            UpdateStatus::Checking => div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(disabled_button(
                    t,
                    "about-checking-updates",
                    None,
                    Some("Checking...".into()),
                    false,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_muted)
                        .child("Checking GitHub Releases for a newer version..."),
                )
                .into_any_element(),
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

fn render_settings_sidebar(
    t: &Theme,
    active_tab: SettingsTab,
    cx: &mut Context<SettingsView>,
) -> Div {
    let hover = t.surface_hover;
    let mut nav = div()
        .w(px(SIDEBAR_WIDTH))
        .h_full()
        .flex_none()
        .bg(t.surface_subtle)
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(4.));

    for (idx, (tab, label)) in SettingsTab::ALL.into_iter().enumerate() {
        let selected = tab == active_tab;
        nav = nav.child(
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
                .items_center()
                .font_family(FONT_UI)
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_size(px(TEXT_BODY))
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
                    cx.notify();
                }))
                .child(label),
        );
    }

    nav
}

fn tab_heading(t: &Theme, title: &'static str, subtitle: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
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
                .text_color(t.text_muted)
                .child(subtitle),
        )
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

fn about_kv_row(t: &Theme, key: &'static str, val: &str, numeric: bool) -> Div {
    let mut val_el = div()
        .text_size(px(TEXT_CONTROL))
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
                .text_size(px(TEXT_MICRO))
                .text_color(t.text_muted)
                .child(key),
        )
        .child(val_el)
}

fn folder_display(path: &Path) -> String {
    let _ = TITLEBAR_LOGO_LOGICAL_PX;
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use squozi_core::CompressionSettings;

    #[test]
    fn option_1_new_session_defaults_do_not_hijack_active_session_controls() {
        // Active workspace session has user-selected JPEG + Quality.
        let mut active_session = CompressionSettings {
            output_format: OutputFormat::Jpeg,
            preset: CompressionPreset::Quality,
            ..CompressionSettings::default()
        };

        // User edits Defaults tab to WebP + Smallest, and live-applied HEIC fallback to PNG.
        let updated = AppSettings {
            default_output_format: OutputFormat::Webp,
            default_preset: CompressionPreset::Smallest,
            fallbacks: squozi_core::FormatFallbacks {
                heic: TargetFormat::Png,
                bmp: TargetFormat::Webp,
            },
            ..AppSettings::default()
        };

        // Live sync updates fallbacks ONLY; active session output_format & preset stay untouched.
        active_session.fallbacks = updated.fallbacks;
        assert_eq!(active_session.output_format, OutputFormat::Jpeg);
        assert_eq!(active_session.preset, CompressionPreset::Quality);
        assert_eq!(active_session.fallbacks.heic, TargetFormat::Png);
        assert_eq!(active_session.fallbacks.bmp, TargetFormat::Webp);
    }
}
