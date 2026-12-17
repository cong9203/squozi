//! Root `WorkspaceView` entity orchestrating Layer 0, full-height Card 1 & Card 2 with
//! integrated `44px` top bars (`1A`/`2B`/`3A`/`4A`), interactive drags (splitter, preview
//! split/pan), `Ctrl+1`/`Ctrl+2` panel collapse guards, and `ExternalPaths` OS Drag & Drop.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, Context, Corners, DragMoveEvent, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    RenderImage, ScrollWheelEvent, Subscription, UniformListScrollHandle, Window,
    WindowControlArea, canvas, div, point, prelude::*, px, size,
};
use squozi_core::{
    AccentColor, BackdropEnvironment, BackdropStatus, CanvasTone, DEFAULT_QUEUE_WIDTH,
    QueueViewMode, ResolvedTheme, SurfaceStyle, ThemeMode, WorkspacePanelState,
};

use crate::images::load_titlebar_logo;
use crate::mock_data::{MockQueueRow, build_mock_queue_rows, generate_mock_preview_image};
use crate::platform::windows::{
    WindowsEnvironment, configure_frameless_window_border, sync_window_theme_frame,
};
use crate::ui::glass_card::glass_card;
use crate::ui::icons::{Icon, icon};
use crate::ui::layer0::{Layer0Key, build_layer0_image, layer0_image_bounds};
use crate::ui::preview_pane::{
    PreviewPaneProps, PreviewViewMode, preview_scale_metrics, render_preview_pane,
};
use crate::ui::prototype_controls::{
    CARD2_WIDTH, PrototypeControlsProps, render_prototype_controls,
};
use crate::ui::queue_pane::{QueuePaneProps, render_queue_pane};
use crate::ui::theme::{CARD_SMOOTHING, FONT_UI, RADIUS_CARD, TEXT_SECTION, Theme, transparent};
use crate::ui::titlebar::{CARD2_TOP_BAR_HEIGHT, Card1TopBarProps, render_card1_top_bar};
use crate::ui::{FocusNext, FocusPrevious, TogglePreview, ToggleQueue};

pub const WORKSPACE_KEY_CONTEXT: &str = "SquoziWorkspace";

const OUTER_INSET: f32 = 10.0;
const CARD_GAP: f32 = 10.0;

#[derive(Debug, Clone, Copy)]
enum ActiveDrag {
    Splitter {
        start_x: f32,
        start_width: f32,
    },
    PreviewSplit {
        start_x: f32,
        start_ratio: f32,
    },
    PreviewPan {
        start_pos: Point<Pixels>,
        start_pan_x: f32,
        start_pan_y: f32,
    },
}

struct FocusHandles {
    root: FocusHandle,
    tb_sidebar: FocusHandle,
    q_mode_card: FocusHandle,
    q_mode_compact: FocusHandle,
    q_clear: FocusHandle,
    tb_add_files: FocusHandle,
    tb_add_folder: FocusHandle,
    q_output_folder: FocusHandle,
    tb_settings: FocusHandle,
    theme: [FocusHandle; 3],
    accent: [FocusHandle; 7],
    surface_style: [FocusHandle; 3],
    ambient_tint_toggle: FocusHandle,
    canvas_tone: [FocusHandle; 2],
    sim_trans: [FocusHandle; 2],
    cta: FocusHandle,
}

impl FocusHandles {
    fn new(cx: &mut Context<WorkspaceView>) -> Self {
        let stop = |cx: &mut Context<WorkspaceView>, idx: isize| {
            cx.focus_handle().tab_stop(true).tab_index(idx)
        };
        Self {
            root: cx.focus_handle(),
            tb_sidebar: stop(cx, 1),
            q_mode_card: stop(cx, 2),
            q_mode_compact: stop(cx, 3),
            q_clear: stop(cx, 4),
            tb_add_files: stop(cx, 5),
            tb_add_folder: stop(cx, 6),
            q_output_folder: stop(cx, 7),
            tb_settings: stop(cx, 8),
            theme: [stop(cx, 9), stop(cx, 10), stop(cx, 11)],
            accent: [
                stop(cx, 12),
                stop(cx, 13),
                stop(cx, 14),
                stop(cx, 15),
                stop(cx, 16),
                stop(cx, 17),
                stop(cx, 18),
            ],
            surface_style: [stop(cx, 19), stop(cx, 20), stop(cx, 21)],
            ambient_tint_toggle: stop(cx, 22),
            canvas_tone: [stop(cx, 23), stop(cx, 24)],
            sim_trans: [stop(cx, 25), stop(cx, 26)],
            cta: stop(cx, 27),
        }
    }
}

pub struct WorkspaceView {
    os_env: WindowsEnvironment,
    theme_mode: ThemeMode,
    last_synced_theme: Option<ResolvedTheme>,
    accent: AccentColor,
    surface_style: SurfaceStyle,
    ambient_tint_enabled: bool,
    canvas_tone: CanvasTone,
    force_transparency_off: bool,

    panels: WorkspacePanelState,
    queue_width: f32,
    queue_view_mode: QueueViewMode,
    queue_items: Vec<MockQueueRow>,
    backup_items: Vec<MockQueueRow>,
    selected_queue_index: usize,
    queue_scroll: UniformListScrollHandle,

    preview_image: Option<Arc<RenderImage>>,
    preview_view_mode: PreviewViewMode,
    zoom_multiplier: f32,
    pan_x: f32,
    pan_y: f32,
    split_ratio: f32,
    hold_compare_active: bool,
    preview_stage_hovered: bool,
    preview_stage_bounds: Rc<Cell<Bounds<Pixels>>>,

    active_drag: Option<ActiveDrag>,

    app_logo: Option<Arc<RenderImage>>,
    layer0_cache: Option<(Layer0Key, Arc<RenderImage>)>,

    drop_hovering: bool,
    last_dnd_event: String,
    action_hint: String,

    focus_handles: FocusHandles,
    _subscriptions: Vec<Subscription>,
}

impl WorkspaceView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let os_env = WindowsEnvironment::query();
        configure_frameless_window_border(window, os_env.is_win11);

        let initial_theme = ThemeMode::System.resolve(os_env.system_dark_mode);
        sync_window_theme_frame(window, os_env.is_win11, initial_theme.is_dark());

        let app_logo = load_titlebar_logo();
        if app_logo.is_none() {
            eprintln!(
                "[Squozi] Warning: assets/icons/squozi.png not found; rendering fallback titlebar mark."
            );
        }

        let mock_rows = build_mock_queue_rows();
        let preview_image = generate_mock_preview_image();

        let focus_handles = FocusHandles::new(cx);
        window.focus(&focus_handles.root, cx);

        let subs = vec![
            cx.observe_window_bounds(window, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |this, _, cx| {
                this.os_env = WindowsEnvironment::query();
                cx.notify();
            }),
        ];

        Self {
            os_env,
            theme_mode: ThemeMode::System,
            last_synced_theme: Some(initial_theme),
            accent: AccentColor::Teal,
            surface_style: SurfaceStyle::Frosted,
            ambient_tint_enabled: true,
            canvas_tone: CanvasTone::DeepTinted,
            force_transparency_off: false,
            panels: WorkspacePanelState::both_visible(),
            queue_width: DEFAULT_QUEUE_WIDTH,
            queue_view_mode: QueueViewMode::Card,
            queue_items: mock_rows.clone(),
            backup_items: mock_rows,
            selected_queue_index: 0,
            queue_scroll: UniformListScrollHandle::new(),
            preview_image,
            preview_view_mode: PreviewViewMode::Split,
            zoom_multiplier: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            split_ratio: 0.5,
            hold_compare_active: false,
            preview_stage_hovered: false,
            preview_stage_bounds: Rc::new(Cell::new(Bounds::default())),
            active_drag: None,
            app_logo,
            layer0_cache: None,
            drop_hovering: false,
            last_dnd_event: "None yet (drop files/folders on Card 1)".to_string(),
            action_hint: "GPUI-CE DirectX 11 prototype mode".to_string(),
            focus_handles,
            _subscriptions: subs,
        }
    }

    fn effective_os_transparency(&self) -> bool {
        !self.force_transparency_off && self.os_env.transparency_enabled
    }

    fn backdrop_status(&self) -> BackdropStatus {
        BackdropStatus::resolve(BackdropEnvironment {
            surface_style: self.surface_style,
            is_win11: self.os_env.is_win11,
            os_transparency_enabled: self.effective_os_transparency(),
        })
    }

    fn ensure_layer0(&mut self, key: Layer0Key) -> Arc<RenderImage> {
        if let Some((cached_key, img)) = &self.layer0_cache
            && *cached_key == key
        {
            return img.clone();
        }
        let img = build_layer0_image(key).unwrap_or_else(|err| {
            eprintln!("[Squozi] Warning: Layer 0 build failed: {err}");
            Arc::new(RenderImage::new(Vec::new()))
        });
        self.layer0_cache = Some((key, img.clone()));
        img
    }

    fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        if !self.panels.toggle_queue() {
            self.action_hint = "Cannot collapse both Queue and Preview simultaneously".to_string();
        }
        cx.notify();
    }

    fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        if !self.panels.toggle_preview() {
            self.action_hint = "Cannot collapse both Queue and Preview simultaneously".to_string();
        }
        cx.notify();
    }

    fn toggle_clear_or_restore(&mut self, cx: &mut Context<Self>) {
        if self.queue_items.is_empty() {
            self.queue_items = self.backup_items.clone();
            self.selected_queue_index = 0;
            self.action_hint = "Restored 300 mock Queue items".to_string();
        } else {
            self.queue_items.clear();
            self.selected_queue_index = 0;
            self.action_hint =
                "Queue cleared (click Restore in Queue header to reload 300 items)".to_string();
        }
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if !self.panels.preview_visible() {
            self.panels = WorkspacePanelState::both_visible();
            cx.notify();
        } else {
            self.toggle_queue(cx);
        }
    }

    fn handle_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = self.active_drag else {
            return;
        };
        match drag {
            ActiveDrag::Splitter {
                start_x,
                start_width,
            } => {
                let dx = f32::from(event.position.x) - start_x;
                self.queue_width = WorkspacePanelState::clamp_queue_width(start_width + dx);
            }
            ActiveDrag::PreviewSplit {
                start_x,
                start_ratio,
            } => {
                let stage_w = f32::from(self.preview_stage_bounds.get().size.width);
                if stage_w > 1.0 {
                    let dx = f32::from(event.position.x) - start_x;
                    self.split_ratio = (start_ratio + dx / stage_w).clamp(0.06, 0.94);
                }
            }
            ActiveDrag::PreviewPan {
                start_pos,
                start_pan_x,
                start_pan_y,
            } => {
                let stage = self.preview_stage_bounds.get();
                let (_fit, _eff, scaled_w, scaled_h) = preview_scale_metrics(
                    f32::from(stage.size.width),
                    f32::from(stage.size.height),
                    self.zoom_multiplier,
                );
                let max_x = (scaled_w * 0.48).max(0.0);
                let max_y = (scaled_h * 0.48).max(0.0);
                let dx = f32::from(event.position.x - start_pos.x);
                let dy = f32::from(event.position.y - start_pos.y);
                self.pan_x = (start_pan_x + dx).clamp(-max_x, max_x);
                self.pan_y = (start_pan_y + dy).clamp(-max_y, max_y);
            }
        }
        cx.notify();
    }

    fn handle_mouse_up(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.active_drag.take().is_some() {
            changed = true;
        }
        if self.hold_compare_active {
            self.hold_compare_active = false;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn handle_preview_wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        if !event.modifiers.control {
            return;
        }
        let dy = f32::from(event.delta.pixel_delta(px(20.)).y);
        if dy == 0.0 {
            return;
        }
        let stage = self.preview_stage_bounds.get();
        let (fit_scale, _, _, _) = preview_scale_metrics(
            f32::from(stage.size.width),
            f32::from(stage.size.height),
            self.zoom_multiplier,
        );
        let max_mult = 4.0 / fit_scale.max(0.05);
        let factor = if dy > 0.0 { 1.15 } else { 1.0 / 1.15 };
        self.zoom_multiplier = (self.zoom_multiplier * factor).clamp(0.20, max_mult);
        cx.stop_propagation();
        cx.notify();
    }

    fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        let stage = self.preview_stage_bounds.get();
        let (fit_scale, _, _, _) = preview_scale_metrics(
            f32::from(stage.size.width),
            f32::from(stage.size.height),
            self.zoom_multiplier,
        );
        let max_mult = 4.0 / fit_scale.max(0.05);
        self.zoom_multiplier = (self.zoom_multiplier * factor).clamp(0.20, max_mult);
        cx.notify();
    }

    fn update_drop_hover(&mut self, inside: bool, paths: &[PathBuf], cx: &mut Context<Self>) {
        let sample = paths
            .first()
            .map(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string())
            })
            .unwrap_or_default();
        let mut dirty = false;
        if self.drop_hovering != inside {
            self.drop_hovering = inside;
            dirty = true;
        }
        if inside && !sample.is_empty() {
            let next = if paths.len() > 1 {
                format!("Hovering: {sample} (+{} more)", paths.len() - 1)
            } else {
                format!("Hovering: {sample}")
            };
            if self.last_dnd_event != next {
                self.last_dnd_event = next;
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    fn clear_drop_hover(&mut self, cx: &mut Context<Self>) {
        if self.drop_hovering {
            self.drop_hovering = false;
            cx.notify();
        }
    }

    fn handle_drop(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        self.drop_hovering = false;
        if !paths.is_empty() {
            self.last_dnd_event = format_dropped_paths(paths);
            self.action_hint = format!("Dropped {} path(s) onto Card 1", paths.len());
        }
        cx.notify();
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let resolved_theme = self.theme_mode.resolve(self.os_env.system_dark_mode);
        if self.last_synced_theme != Some(resolved_theme) {
            sync_window_theme_frame(window, self.os_env.is_win11, resolved_theme.is_dark());
            self.last_synced_theme = Some(resolved_theme);
        }

        let status = self.backdrop_status();
        let effective_glass = status.is_glass_active();
        let effective_surface = status.effective_surface(self.surface_style);
        let glass_params = effective_surface.glass_params();
        let theme = Theme::new(
            resolved_theme,
            self.accent,
            self.canvas_tone,
            effective_glass,
            glass_params,
        );

        let layer0_key = Layer0Key::new(
            resolved_theme,
            self.accent,
            self.canvas_tone,
            glass_params.glow_intensity,
            self.ambient_tint_enabled,
        );
        let layer0 = self.ensure_layer0(layer0_key);

        let viewport = window.viewport_size();
        let vp_w = f32::from(viewport.width).max(360.0);
        let vp_h = f32::from(viewport.height).max(200.0);
        let scale = window.scale_factor();

        let body_top = OUTER_INSET;
        let body_h = (vp_h - OUTER_INSET * 2.0).max(120.0);
        let card1_w = (vp_w - OUTER_INSET * 2.0 - CARD_GAP - CARD2_WIDTH).max(200.0);
        let card1_bounds = Bounds::new(
            point(px(OUTER_INSET), px(body_top)),
            size(px(card1_w), px(body_h)),
        );
        let card2_bounds = Bounds::new(
            point(px(OUTER_INSET + card1_w + CARD_GAP), px(body_top)),
            size(px(CARD2_WIDTH), px(body_h)),
        );
        let vp_size = size(px(vp_w), px(vp_h));

        let active_item = self.queue_items.get(self.selected_queue_index);
        let active_filename = active_item
            .map(|i| i.filename.as_str())
            .unwrap_or("IMG_2026_0001.heic");
        let active_orig = active_item
            .map(|i| i.original_size_label.as_str())
            .unwrap_or("3.42 MB");
        let active_comp = active_item
            .map(|i| i.compressed_size_label.as_str())
            .unwrap_or("1.28 MB");
        let active_delta = active_item
            .map(|i| i.delta_label.as_str())
            .unwrap_or("-62%");
        let active_summary = active_item
            .map(|i| i.size_summary.as_str())
            .unwrap_or("3.42 MB → 1.28 MB");

        let queue_visible = self.panels.queue_visible();
        let preview_visible = self.panels.preview_visible();

        let card1_top_bar = render_card1_top_bar(Card1TopBarProps {
            theme: &theme,
            card1_width: card1_w,
            queue_visible,
            queue_count: self.queue_items.len(),
            queue_view_mode: self.queue_view_mode,
            active_filename,
            active_size_summary: active_summary,
            app_logo: self.app_logo.as_ref(),
            sidebar_focus: &self.focus_handles.tb_sidebar,
            card_mode_focus: &self.focus_handles.q_mode_card,
            compact_mode_focus: &self.focus_handles.q_mode_compact,
            clear_focus: &self.focus_handles.q_clear,
            add_files_focus: &self.focus_handles.tb_add_files,
            add_folder_focus: &self.focus_handles.tb_add_folder,
            on_toggle_sidebar: Box::new(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            on_set_view_mode: Box::new(cx.listener(|this, mode, _, cx| {
                this.queue_view_mode = *mode;
                this.action_hint = match mode {
                    QueueViewMode::Card => "Queue switched to Card View (60px)".to_string(),
                    QueueViewMode::Compact => "Queue switched to Compact List (36px)".to_string(),
                };
                cx.notify();
            })),
            on_clear_or_restore: Box::new(
                cx.listener(|this, _, _, cx| this.toggle_clear_or_restore(cx)),
            ),
            on_add_files: Box::new(cx.listener(|this, _, _, cx| {
                this.action_hint =
                    "+ Add Files placeholder (file ingestion arrives in Brief #02)".to_string();
                cx.notify();
            })),
            on_add_folder: Box::new(cx.listener(|this, _, _, cx| {
                this.action_hint =
                    "+ Add Folder placeholder (folder scan arrives in Brief #02)".to_string();
                cx.notify();
            })),
        });

        let mut card1_body = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex_row();

        if queue_visible {
            let queue_pane = render_queue_pane(QueuePaneProps {
                theme: &theme,
                items: &self.queue_items,
                selected_index: self.selected_queue_index,
                view_mode: self.queue_view_mode,
                scroll_handle: &self.queue_scroll,
                output_folder_focus: &self.focus_handles.q_output_folder,
                on_select_item: Box::new(cx.listener(|this, idx, _, cx| {
                    this.selected_queue_index = *idx;
                    cx.notify();
                })),
                on_open_output_folder: Box::new(cx.listener(|this, _, _, cx| {
                    this.action_hint =
                        "Open Output Folder placeholder (wired in Brief #05)".to_string();
                    cx.notify();
                })),
            });

            let mut queue_col = div().h_full().min_w_0();
            if preview_visible {
                queue_col = queue_col.w(px(self.queue_width)).flex_none();
            } else {
                queue_col = queue_col.flex_1();
            }
            card1_body = card1_body.child(queue_col.child(queue_pane));
        }

        if queue_visible && preview_visible {
            let hover_accent = theme.accent_core;
            let current_q_width = self.queue_width;
            let splitter_dragging = matches!(self.active_drag, Some(ActiveDrag::Splitter { .. }));
            card1_body = card1_body.child(
                div()
                    .id("card1-splitter")
                    .group("card1-splitter")
                    .relative()
                    .w(px(8.))
                    .mx(px(-4.))
                    .h_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_col_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            if event.click_count >= 2 {
                                this.active_drag = None;
                                this.toggle_preview(cx);
                                cx.stop_propagation();
                                return;
                            }
                            this.active_drag = Some(ActiveDrag::Splitter {
                                start_x: f32::from(event.position.x),
                                start_width: current_q_width,
                            });
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .w(px(2.))
                            .h(px(44.))
                            .rounded_full()
                            .bg(if splitter_dragging {
                                hover_accent
                            } else {
                                transparent()
                            })
                            .group_hover("card1-splitter", move |s| s.bg(hover_accent)),
                    ),
            );
        }

        if preview_visible {
            let current_split = self.split_ratio;
            let current_pan_x = self.pan_x;
            let current_pan_y = self.pan_y;

            let preview_pane = render_preview_pane(PreviewPaneProps {
                theme: &theme,
                queue_visible,
                preview_image: self.preview_image.as_ref(),
                active_original_size: active_orig,
                active_compressed_size: active_comp,
                active_delta_label: active_delta,
                view_mode: self.preview_view_mode,
                zoom_multiplier: self.zoom_multiplier,
                pan_x: self.pan_x,
                pan_y: self.pan_y,
                split_ratio: self.split_ratio,
                hold_compare_active: self.hold_compare_active,
                stage_hovered: self.preview_stage_hovered,
                stage_bounds: self.preview_stage_bounds.clone(),
                on_stage_hover: Box::new(cx.listener(|this, hovered, _, cx| {
                    if this.preview_stage_hovered != *hovered {
                        this.preview_stage_hovered = *hovered;
                        cx.notify();
                    }
                })),
                on_pan_start: Box::new(cx.listener(move |this, pos, window, cx| {
                    window.focus(&this.focus_handles.root, cx);
                    this.active_drag = Some(ActiveDrag::PreviewPan {
                        start_pos: *pos,
                        start_pan_x: current_pan_x,
                        start_pan_y: current_pan_y,
                    });
                })),
                on_split_start: Box::new(cx.listener(move |this, pos: &Point<Pixels>, _, _| {
                    this.active_drag = Some(ActiveDrag::PreviewSplit {
                        start_x: f32::from(pos.x),
                        start_ratio: current_split,
                    });
                })),
                on_scroll_wheel: Box::new(cx.listener(|this, event, _, cx| {
                    this.handle_preview_wheel(event, cx);
                })),
                on_set_view_mode: Box::new(cx.listener(|this, mode, _, cx| {
                    this.preview_view_mode = *mode;
                    cx.notify();
                })),
                on_hold_compare_start: Box::new(cx.listener(|this, _, _, cx| {
                    this.hold_compare_active = true;
                    cx.notify();
                })),
                on_zoom_out: Box::new(cx.listener(|this, _, _, cx| {
                    this.zoom_by(1.0 / 1.25, cx);
                })),
                on_zoom_in: Box::new(cx.listener(|this, _, _, cx| {
                    this.zoom_by(1.25, cx);
                })),
                on_fit: Box::new(cx.listener(|this, _, _, cx| {
                    this.zoom_multiplier = 1.0;
                    this.pan_x = 0.0;
                    this.pan_y = 0.0;
                    cx.notify();
                })),
            });

            card1_body = card1_body.child(div().flex_1().min_w_0().h_full().child(preview_pane));
        }

        let mut card1_shell = div()
            .id("card1-drop-zone")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .on_drag_move::<ExternalPaths>(cx.listener(
                |this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let inside = event.bounds.contains(&event.event.position);
                    if let Some(paths) = event.dragged_item().downcast_ref::<ExternalPaths>() {
                        this.update_drop_hover(inside, paths.paths(), cx);
                    }
                },
            ))
            .on_file_drop_exit(cx.listener(|this, _, _, cx| {
                this.clear_drop_hover(cx);
            }))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.handle_drop(paths.paths(), cx);
            }))
            .child(card1_top_bar)
            .child(card1_body);

        // Accent drop-hover overlay over Card 1 only while dragging ExternalPaths over it.
        let external_drag_active = cx
            .active_drag()
            .is_some_and(|d| d.value.downcast_ref::<ExternalPaths>().is_some());
        if external_drag_active && self.drop_hovering {
            card1_shell = card1_shell.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS_CARD))
                    .rounded_smoothing(CARD_SMOOTHING)
                    .bg(theme.accent_soft_tint)
                    .border_2()
                    .border_color(theme.accent_core)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .px(px(20.))
                            .py(px(14.))
                            .rounded(px(12.))
                            .bg(theme.surface_opaque)
                            .border_1()
                            .border_color(theme.accent_border_tint)
                            .child(div().text_color(theme.accent_core).child(icon(
                                Icon::UploadSimple,
                                24.0,
                                theme.accent_core,
                            )))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(TEXT_SECTION))
                                    .text_color(theme.text_primary)
                                    .child("Drop files or folders to inspect OS Drag & Drop"),
                            ),
                    ),
            );
        }

        let os_env_label = format!(
            "{} · OS Transparency: {}",
            self.os_env.display_os_label(),
            if self.os_env.transparency_enabled {
                "On"
            } else {
                "Off"
            }
        );
        let metrics_label = format!("{:.0} x {:.0} · {:.0}% DPI", vp_w, vp_h, scale * 100.0);

        let card2_content = render_prototype_controls(
            PrototypeControlsProps {
                theme: &theme,
                resolved_theme,
                theme_mode: self.theme_mode,
                accent: self.accent,
                surface_style: self.surface_style,
                ambient_tint_enabled: self.ambient_tint_enabled,
                force_transparency_off: self.force_transparency_off,
                canvas_tone: self.canvas_tone,
                backdrop_status_label: status.status_label(),
                os_environment_label: &os_env_label,
                window_metrics_label: &metrics_label,
                last_dnd_event: &self.last_dnd_event,
                action_hint: &self.action_hint,
                queue_count: self.queue_items.len(),
                settings_focus: &self.focus_handles.tb_settings,
                theme_focus: &self.focus_handles.theme,
                accent_focus: &self.focus_handles.accent,
                surface_focus: &self.focus_handles.surface_style,
                ambient_tint_focus: &self.focus_handles.ambient_tint_toggle,
                tone_focus: &self.focus_handles.canvas_tone,
                trans_focus: &self.focus_handles.sim_trans,
                cta_focus: &self.focus_handles.cta,
                on_settings: Box::new(cx.listener(|this, _, _, cx| {
                    this.action_hint =
                        "SettingsWindow placeholder (arrives in a later brief)".to_string();
                    cx.notify();
                })),
                on_theme_mode: Box::new(cx.listener(|this, mode, _, cx| {
                    this.theme_mode = *mode;
                    cx.notify();
                })),
                on_accent: Box::new(cx.listener(|this, accent, _, cx| {
                    this.accent = *accent;
                    cx.notify();
                })),
                on_surface_style: Box::new(cx.listener(|this, style: &SurfaceStyle, _, cx| {
                    this.surface_style = *style;
                    this.action_hint = format!("Surface Style: {}", style.display_name());
                    cx.notify();
                })),
                on_toggle_ambient_tint: Box::new(cx.listener(|this, _, _, cx| {
                    this.ambient_tint_enabled = !this.ambient_tint_enabled;
                    this.action_hint = if this.ambient_tint_enabled {
                        "Ambient Tint: On".to_string()
                    } else {
                        "Ambient Tint: Off".to_string()
                    };
                    cx.notify();
                })),
                on_canvas_tone: Box::new(cx.listener(|this, tone: &CanvasTone, _, cx| {
                    this.canvas_tone = *tone;
                    this.action_hint = format!("Canvas Tone: {}", tone.display_name());
                    cx.notify();
                })),
                on_simulated_transparency: Box::new(cx.listener(|this, force_off, _, cx| {
                    this.force_transparency_off = *force_off;
                    cx.notify();
                })),
                on_cta: Box::new(cx.listener(|this, _, _, cx| {
                    this.action_hint =
                        "CTA verified — compression pipeline arrives in later briefs".to_string();
                    cx.notify();
                })),
            },
            window,
        );

        let card1 = glass_card(&theme, card1_bounds, vp_size, &layer0, card1_shell);
        let card2 = glass_card(&theme, card2_bounds, vp_size, &layer0, card2_content);

        // 4A: Seamless drag regions across the 10px top inset and the 10px inter-card gap header.
        let top_inset_drag = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(OUTER_INSET))
            .window_control_area(WindowControlArea::Drag);
        let inter_card_gap_drag = div()
            .absolute()
            .top(px(OUTER_INSET))
            .left(px(OUTER_INSET + card1_w))
            .w(px(CARD_GAP))
            .h(px(CARD2_TOP_BAR_HEIGHT))
            .window_control_area(WindowControlArea::Drag);

        div()
            .id("squozi-workspace-root")
            .relative()
            .size_full()
            .font_family(FONT_UI)
            .text_color(theme.text_primary)
            .bg(theme.canvas_bg)
            .track_focus(&self.focus_handles.root)
            .key_context(WORKSPACE_KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &ToggleQueue, _, cx| this.toggle_queue(cx)))
            .on_action(cx.listener(|this, _: &TogglePreview, _, cx| this.toggle_preview(cx)))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "space"
                    && !ev.keystroke.modifiers.modified()
                    && !ev.is_held
                    && this.panels.preview_visible()
                {
                    this.hold_compare_active = true;
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, ev: &KeyUpEvent, _, cx| {
                if ev.keystroke.key == "space" && this.hold_compare_active {
                    this.hold_compare_active = false;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                this.handle_mouse_move(ev, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.handle_mouse_up(cx);
                }),
            )
            // Layer 0 full-window ambient canvas (painted via `paint_image` with 2-texel
            // edge-clamped padding so DirectX bilinear sampling never bleeds atlas black).
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let _ = window.paint_image(
                            bounds,
                            layer0_image_bounds(bounds.size),
                            Corners::default(),
                            0.0,
                            layer0.clone(),
                            0,
                            false,
                        );
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(top_inset_drag)
            .child(inter_card_gap_drag)
            .child(card1)
            .child(card2)
    }
}

fn format_dropped_paths(paths: &[PathBuf]) -> String {
    let total = paths.len();
    let dirs = paths.iter().filter(|p| p.is_dir()).count();
    let files = total.saturating_sub(dirs);

    let sample = paths
        .first()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        })
        .unwrap_or_default();

    let suffix = if total > 1 {
        format!(" (+{} more)", total - 1)
    } else {
        String::new()
    };

    format!("{total} dropped ({files} file(s), {dirs} folder(s)): {sample}{suffix}")
}
