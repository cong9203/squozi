//! Root `WorkspaceView` entity orchestrating Layer 0, full-height Card 1 & Card 2,
//! dedicated Ingestion/Thumbnail and Live Preview worker lanes (non-blocking `crossbeam-channel`
//! bridged via `cx.background_executor()`), Production Compression Controls, Empty State,
//! interactive drags (splitter, preview split/pan, quality slider), `ArrowUp`/`ArrowDown`
//! navigation, `Ctrl+1`/`Ctrl+2` panel collapse guards, and `ExternalPaths` OS Drag & Drop.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossbeam_channel::Receiver;
use gpui::{
    Bounds, Context, Corners, DragMoveEvent, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    RenderImage, ScrollStrategy, ScrollWheelEvent, Subscription, Task, TitlebarOptions,
    UniformListScrollHandle, Window, WindowBounds, WindowControlArea, WindowHandle, WindowOptions,
    canvas, div, point, prelude::*, px, size,
};
use squozi_core::{
    AccentColor, AlphaBackground, AppSettings, BackdropEnvironment, BackdropStatus, CanvasTone,
    CompressionPreset, CompressionSettings, CtaKind, DEFAULT_QUEUE_WIDTH, InputFormat,
    OutputFormat, OutputMode, OutputModeKind, QueueItemStatus, QueueViewMode, ResolvedTheme,
    SavedWindowBounds, SettingsPaths, SurfaceStyle, TargetFormat, ThemeMode, WorkspacePanelState,
    compute_cta_state, format_bytes, format_savings_delta, load_settings, resolve_output_target,
    resolve_settings_paths, save_settings,
};

use crate::images::load_titlebar_logo;
use crate::platform::windows::{
    WindowsEnvironment, configure_frameless_window_border, reveal_window_after_first_frame,
    sync_window_theme_frame,
};
use crate::ui::compression_controls::{
    ANIM_SEG_CODEC_TAB, ANIM_SEG_FORMAT, ANIM_SEG_JPEG_CHROMA, ANIM_SEG_JPEG_MATTE,
    ANIM_SEG_METADATA, ANIM_SEG_PNG_EFFORT, ANIM_SEG_PRESET, ANIM_SEG_WEBP_EFFORT,
    ANIM_TOGGLE_JPEG_PROGRESSIVE, ANIM_TOGGLE_PNG_DITHERING, ANIM_TOGGLE_PNG_LOSSY,
    ANIM_TOGGLE_PRESERVE_STRUCTURE, ANIM_TOGGLE_WEBP_LOSSLESS, ActiveTextField, CARD2_WIDTH,
    CompressionControlsProps, SliderTarget, render_compression_controls,
    render_save_mode_dropdown_menu,
};
use crate::ui::glass_card::glass_card;
use crate::ui::icons::{Icon, icon};
use crate::ui::layer0::{Layer0Key, build_layer0_image, layer0_image_bounds};
use crate::ui::overwrite_modal::{OverwriteModalProps, OverwriteSummary, render_overwrite_modal};
use crate::ui::preview_pane::{
    PreviewPaneProps, PreviewViewMode, preview_scale_metrics, render_preview_pane,
};
use crate::ui::primitives::{ButtonKind, ControlAnimState, button};
use crate::ui::queue_pane::{QueueItem, QueuePaneProps, render_queue_pane};
use crate::ui::settings_window::{
    SETTINGS_DEFAULT_HEIGHT, SETTINGS_DEFAULT_WIDTH, SETTINGS_MIN_HEIGHT, SETTINGS_MIN_WIDTH,
    SettingsView,
};
use crate::ui::theme::{
    CARD_SMOOTHING, FONT_UI, RADIUS_CARD, TEXT_CONTROL, TEXT_SECTION, Theme, transparent,
};
use crate::ui::titlebar::{CARD2_TOP_BAR_HEIGHT, Card1TopBarProps, render_card1_top_bar};
use crate::ui::{FocusNext, FocusPrevious, TogglePreview, ToggleQueue};
use crate::workers::batch::{
    BatchEvent, BatchJobItem, BatchRunConfig, select_batch_item_ids, spawn_batch_run,
    strip_verbatim_prefix,
};
use crate::workers::ingestion::{IngestionEvent, IngestionWorker, SUPPORTED_EXTENSIONS};
use crate::workers::preview::{
    PreviewCacheStats, PreviewEvent, PreviewRequest, PreviewWorker, is_preview_result_current,
};
use crate::workers::updater::{UpdateStatus, UpdaterEvent, UpdaterWorker, can_restart_for_update};

pub const WORKSPACE_KEY_CONTEXT: &str = "SquoziWorkspace";

const OUTER_INSET: f32 = 10.0;
const CARD_GAP: f32 = 10.0;
const SLIDER_DEBOUNCE_MS: u64 = 150;
const MAX_EVENT_DRAIN_BATCH: usize = 64;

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
    QualitySlider {
        target: SliderTarget,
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
    cta: FocusHandle,
    modal_cancel: FocusHandle,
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
            cta: stop(cx, 9),
            modal_cancel: cx.focus_handle().tab_stop(true),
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

    panels: WorkspacePanelState,
    queue_width: f32,
    queue_view_mode: QueueViewMode,
    queue_items: Vec<QueueItem>,
    canonical_paths: HashSet<PathBuf>,
    selected_queue_index: usize,
    queue_scroll: UniformListScrollHandle,

    // Production compression settings & save mode
    settings: CompressionSettings,
    custom_codec_tab: TargetFormat,
    output_mode: OutputMode,
    saved_subfolder_name: String,
    saved_suffix_name: String,
    saved_custom_folder: Option<PathBuf>,
    saved_preserve_structure: bool,
    active_text_field: Option<ActiveTextField>,
    jpeg_hex_draft: String,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    control_anims: HashMap<&'static str, ControlAnimState>,
    save_mode_dropdown_open: bool,
    save_mode_trigger_bounds: Rc<Cell<Bounds<Pixels>>>,

    // Persistent app settings, single-instance SettingsWindow & Overwrite modal
    app_settings: AppSettings,
    settings_paths: SettingsPaths,
    settings_window: Option<WindowHandle<SettingsView>>,
    pending_overwrite: Option<OverwriteSummary>,
    bounds_save_task: Option<Task<()>>,
    bounds_dirty: bool,

    // Batch processing & CTA lifecycle state
    batch_running: bool,
    batch_running_flag: Arc<AtomicBool>,
    has_completed_run: bool,
    settings_dirty_after_run: bool,
    batch_completed: usize,
    batch_total: usize,
    batch_cancel: Option<Arc<AtomicBool>>,
    batch_task: Option<Task<()>>,
    last_batch_output_dir: Option<PathBuf>,

    // Live Preview state
    preview_original_image: Option<Arc<RenderImage>>,
    preview_compressed_image: Option<Arc<RenderImage>>,
    preview_image_width: u32,
    preview_image_height: u32,
    preview_has_alpha: bool,
    preview_loading: bool,
    preview_error: Option<String>,
    preview_request_id: u64,
    preview_cancel: Arc<AtomicBool>,
    preview_debounce_task: Option<Task<()>>,

    preview_view_mode: PreviewViewMode,
    zoom_multiplier: f32,
    pan_x: f32,
    pan_y: f32,
    split_ratio: f32,
    hold_compare_active: bool,
    preview_stage_hovered: bool,
    preview_stage_bounds: Rc<Cell<Bounds<Pixels>>>,

    active_drag: Option<ActiveDrag>,

    // Dedicated background workers
    ingestion_worker: IngestionWorker,
    preview_worker: PreviewWorker,
    preview_cache_stats: PreviewCacheStats,
    updater_worker: UpdaterWorker,
    update_status: UpdateStatus,
    _worker_tasks: Vec<Task<()>>,

    app_logo: Option<Arc<RenderImage>>,
    layer0_cache: Option<(Layer0Key, Arc<RenderImage>)>,

    drop_hovering: bool,
    action_hint: String,

    focus_handles: FocusHandles,
    _subscriptions: Vec<Subscription>,
}

impl Drop for WorkspaceView {
    fn drop(&mut self) {
        if self.bounds_dirty && self.app_settings.remember_window_bounds {
            let _ = save_settings(&self.settings_paths, &self.app_settings);
        }
        self.preview_cancel.store(true, Ordering::Relaxed);
        if let Some(cancel) = &self.batch_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        self.ingestion_worker.shutdown();
        self.preview_worker.shutdown();
        self.updater_worker.shutdown();
    }
}

/// Safely merges observed window bounds into persisted [`SavedWindowBounds`]:
/// - Ignores minimized/iconic coordinates (`<= -16000` or below minimum window size).
/// - When maximized, preserves the last known non-maximized `(x, y, width, height)` and only
///   updates `maximized = true`.
fn merge_observed_window_bounds(
    prev: Option<SavedWindowBounds>,
    observed: WindowBounds,
    is_maximized: bool,
) -> Option<SavedWindowBounds> {
    let rect = observed.get_bounds();
    let x = f32::from(rect.origin.x).round() as i32;
    let y = f32::from(rect.origin.y).round() as i32;
    let w = f32::from(rect.size.width).max(0.0).round() as u32;
    let h = f32::from(rect.size.height).max(0.0).round() as u32;

    if x <= -16_000 || y <= -16_000 || w < crate::MAIN_MIN_WIDTH || h < crate::MAIN_MIN_HEIGHT {
        return None;
    }

    if is_maximized || matches!(observed, WindowBounds::Maximized(_)) {
        return prev.map(|p| SavedWindowBounds {
            maximized: true,
            ..p
        });
    }

    Some(SavedWindowBounds {
        x,
        y,
        width: w,
        height: h,
        maximized: false,
    })
}

/// Blocks on a `crossbeam_channel::Receiver::recv()` (intended to run strictly on
/// `cx.background_executor()`, NEVER on the GPUI foreground UI thread) and drains up to
/// `MAX_EVENT_DRAIN_BATCH` immediately available events into one batch.
fn recv_event_batch<T>(rx: &Receiver<T>) -> Option<Vec<T>> {
    let first = rx.recv().ok()?;
    let mut batch = Vec::with_capacity(8);
    batch.push(first);
    while batch.len() < MAX_EVENT_DRAIN_BATCH {
        match rx.try_recv() {
            Ok(ev) => batch.push(ev),
            Err(_) => break,
        }
    }
    Some(batch)
}

impl WorkspaceView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let os_env = WindowsEnvironment::query();
        configure_frameless_window_border(window, os_env.is_win11);

        let settings_paths = resolve_settings_paths();
        let loaded = load_settings(&settings_paths);
        let app_settings = loaded.settings;

        let initial_theme = app_settings.theme_mode.resolve(os_env.system_dark_mode);
        sync_window_theme_frame(window, os_env.is_win11, initial_theme.is_dark());
        reveal_window_after_first_frame(window, true);

        let app_logo = load_titlebar_logo();
        if app_logo.is_none() {
            eprintln!(
                "[Squozi] Warning: assets/icons/squozi.png not found; rendering fallback titlebar mark."
            );
        }

        let batch_running_flag = Arc::new(AtomicBool::new(false));
        let (ingestion_worker, ingestion_rx) = IngestionWorker::spawn();
        let (preview_worker, preview_rx) = PreviewWorker::spawn();
        let (updater_worker, updater_rx) = UpdaterWorker::spawn(batch_running_flag.clone());

        // Bridge IngestionWorker crossbeam events to UI thread via background_executor (never block UI).
        let ingestion_task = cx.spawn(async move |this, cx| {
            loop {
                let rx = ingestion_rx.clone();
                let batch = cx
                    .background_executor()
                    .spawn(async move { recv_event_batch(&rx) })
                    .await;
                let Some(events) = batch else {
                    break;
                };
                let keep_going = this
                    .update(cx, |view, cx| {
                        view.apply_ingestion_events(events, cx);
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        });

        // Bridge PreviewWorker crossbeam events to UI thread via background_executor (never block UI).
        let preview_task = cx.spawn(async move |this, cx| {
            loop {
                let rx = preview_rx.clone();
                let batch = cx
                    .background_executor()
                    .spawn(async move { recv_event_batch(&rx) })
                    .await;
                let Some(events) = batch else {
                    break;
                };
                let keep_going = this
                    .update(cx, |view, cx| {
                        view.apply_preview_events(events, cx);
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        });

        // Bridge UpdaterWorker crossbeam events to UI thread via background_executor (never block UI).
        let updater_task = cx.spawn(async move |this, cx| {
            loop {
                let rx = updater_rx.clone();
                let batch = cx
                    .background_executor()
                    .spawn(async move { recv_event_batch(&rx) })
                    .await;
                let Some(events) = batch else {
                    break;
                };
                let keep_going = this
                    .update(cx, |view, cx| {
                        view.apply_updater_events(events, cx);
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        });

        let mut worker_tasks = vec![ingestion_task, preview_task, updater_task];

        // Silent background update check ~3s after startup when enabled (skipped in smoke mode).
        if app_settings.auto_check_updates && std::env::var_os("SQUOZI_SMOKE_EXIT_MS").is_none() {
            let startup_check_task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = this.update(cx, |view, cx| {
                    if view.app_settings.auto_check_updates
                        && matches!(view.update_status, UpdateStatus::Idle)
                    {
                        view.check_for_updates(cx);
                    }
                });
            });
            worker_tasks.push(startup_check_task);
        }

        let focus_handles = FocusHandles::new(cx);
        window.focus(&focus_handles.root, cx);

        let subs = vec![
            cx.observe_window_bounds(window, |this, window, cx| {
                this.save_mode_dropdown_open = false;
                this.record_window_bounds_if_enabled(window, cx);
                cx.notify();
            }),
            cx.observe_window_appearance(window, |this, _, cx| {
                this.os_env = WindowsEnvironment::query();
                cx.notify();
            }),
        ];

        let mut initial_compression = CompressionSettings {
            output_format: app_settings.default_output_format,
            fallbacks: app_settings.fallbacks,
            metadata_mode: app_settings.default_metadata_mode,
            ..CompressionSettings::default()
        };
        initial_compression.apply_preset(app_settings.default_preset);
        let initial_output_mode = app_settings.initial_output_mode();
        let initial_hint = loaded
            .warning
            .unwrap_or_else(|| "Drop images or click + Add Files to begin".to_string());

        Self {
            os_env,
            theme_mode: app_settings.theme_mode,
            last_synced_theme: Some(initial_theme),
            accent: app_settings.accent_color,
            surface_style: app_settings.surface_style,
            ambient_tint_enabled: app_settings.ambient_tint,
            canvas_tone: app_settings.canvas_tone,
            panels: WorkspacePanelState::both_visible(),
            queue_width: DEFAULT_QUEUE_WIDTH,
            queue_view_mode: app_settings.default_queue_view,
            queue_items: Vec::new(),
            canonical_paths: HashSet::new(),
            selected_queue_index: 0,
            queue_scroll: UniformListScrollHandle::new(),
            settings: initial_compression,
            custom_codec_tab: TargetFormat::Jpeg,
            output_mode: initial_output_mode,
            saved_subfolder_name: app_settings.default_subfolder_name.clone(),
            saved_suffix_name: app_settings.default_suffix.clone(),
            saved_custom_folder: app_settings.default_custom_folder.clone(),
            saved_preserve_structure: app_settings.preserve_folder_structure,
            active_text_field: None,
            jpeg_hex_draft: "#FFFFFF".to_string(),
            slider_bounds: Rc::new(Cell::new(Bounds::default())),
            control_anims: HashMap::new(),
            save_mode_dropdown_open: false,
            save_mode_trigger_bounds: Rc::new(Cell::new(Bounds::default())),
            app_settings,
            settings_paths,
            settings_window: None,
            pending_overwrite: None,
            bounds_save_task: None,
            bounds_dirty: false,
            batch_running: false,
            batch_running_flag,
            has_completed_run: false,
            settings_dirty_after_run: false,
            batch_completed: 0,
            batch_total: 0,
            batch_cancel: None,
            batch_task: None,
            last_batch_output_dir: None,
            preview_original_image: None,
            preview_compressed_image: None,
            preview_image_width: 0,
            preview_image_height: 0,
            preview_has_alpha: false,
            preview_loading: false,
            preview_error: None,
            preview_request_id: 0,
            preview_cancel: Arc::new(AtomicBool::new(false)),
            preview_debounce_task: None,
            preview_view_mode: PreviewViewMode::Split,
            zoom_multiplier: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            split_ratio: 0.5,
            hold_compare_active: false,
            preview_stage_hovered: false,
            preview_stage_bounds: Rc::new(Cell::new(Bounds::default())),
            active_drag: None,
            ingestion_worker,
            preview_worker,
            preview_cache_stats: PreviewCacheStats::default(),
            updater_worker,
            update_status: UpdateStatus::Idle,
            _worker_tasks: worker_tasks,
            app_logo,
            layer0_cache: None,
            drop_hovering: false,
            action_hint: initial_hint,
            focus_handles,
            _subscriptions: subs,
        }
    }

    fn record_window_bounds_if_enabled(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.app_settings.remember_window_bounds {
            self.bounds_save_task = None;
            self.bounds_dirty = false;
            return;
        }
        let Some(next) = merge_observed_window_bounds(
            self.app_settings.window_bounds,
            window.window_bounds(),
            window.is_maximized(),
        ) else {
            return;
        };
        if self.app_settings.window_bounds == Some(next) {
            return;
        }
        self.app_settings.window_bounds = Some(next);
        self.bounds_dirty = true;
        let paths = self.settings_paths.clone();
        let snapshot = self.app_settings.clone();
        self.bounds_save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let _ = cx
                .background_executor()
                .spawn(async move { save_settings(&paths, &snapshot) })
                .await;
            let _ = this.update(cx, |view, _| {
                view.bounds_dirty = false;
            });
        }));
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

    fn backdrop_status(&self) -> BackdropStatus {
        BackdropStatus::resolve(BackdropEnvironment {
            surface_style: self.surface_style,
            is_win11: self.os_env.is_win11,
            os_transparency_enabled: self.os_env.transparency_enabled,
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

    fn selected_item(&self) -> Option<&QueueItem> {
        self.queue_items.get(self.selected_queue_index)
    }

    fn apply_ingestion_events(&mut self, events: Vec<IngestionEvent>, cx: &mut Context<Self>) {
        let current_gen = self.ingestion_worker.current_generation();
        let was_empty = self.queue_items.is_empty();
        let mut changed = false;

        for event in events {
            match event {
                IngestionEvent::ItemsBatch { generation, items } => {
                    if generation != current_gen {
                        continue;
                    }
                    for item in items {
                        if self.canonical_paths.insert(item.canonical_path.clone()) {
                            self.queue_items.push(QueueItem {
                                id: item.id,
                                path: item.path,
                                canonical_path: item.canonical_path,
                                filename: item.filename,
                                relative_subpath: item.relative_subpath,
                                input_format: item.input_format,
                                original_bytes: item.original_bytes,
                                preview_compressed_bytes: None,
                                preview_format_changed: false,
                                status: QueueItemStatus::Pending,
                                thumbnail: None,
                            });
                            changed = true;
                        }
                    }
                }
                IngestionEvent::ThumbnailReady {
                    generation,
                    item_id,
                    thumbnail,
                } => {
                    if generation != current_gen {
                        continue;
                    }
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.thumbnail = Some(thumbnail);
                        changed = true;
                    }
                }
                IngestionEvent::ItemError {
                    generation,
                    item_id,
                    error,
                } => {
                    if generation != current_gen {
                        continue;
                    }
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.status = QueueItemStatus::Error(error);
                        changed = true;
                    }
                }
                IngestionEvent::ScanComplete {
                    generation,
                    added_count,
                    skipped_duplicates,
                    skipped_unsupported,
                } => {
                    if generation != current_gen {
                        continue;
                    }
                    self.action_hint = format_ingestion_summary(
                        added_count,
                        skipped_duplicates,
                        skipped_unsupported,
                    );
                    changed = true;
                }
            }
        }

        if was_empty && !self.queue_items.is_empty() {
            self.selected_queue_index = 0;
            self.reset_preview_viewport();
            self.schedule_preview(0, cx);
        }

        if changed {
            cx.notify();
        }
    }

    fn apply_preview_events(&mut self, events: Vec<PreviewEvent>, cx: &mut Context<Self>) {
        let selected_id = self.selected_item().map(|i| i.id);
        let mut changed = false;

        for event in events {
            match event {
                PreviewEvent::OriginalReady(res) => {
                    if !is_preview_result_current(
                        self.preview_request_id,
                        res.request_id,
                        selected_id,
                        res.item_id,
                    ) {
                        continue;
                    }
                    self.preview_original_image = Some(res.original_image);
                    self.preview_image_width = res.display_width;
                    self.preview_image_height = res.display_height;
                    self.preview_has_alpha = res.has_alpha;
                    self.preview_error = None;
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == res.item_id) {
                        item.original_bytes = res.original_bytes;
                    }
                    changed = true;
                }
                PreviewEvent::CompressedReady(res) => {
                    if !is_preview_result_current(
                        self.preview_request_id,
                        res.request_id,
                        selected_id,
                        res.item_id,
                    ) {
                        continue;
                    }
                    self.preview_compressed_image = Some(res.compressed_image);
                    self.preview_has_alpha = self.preview_has_alpha || res.has_alpha;
                    self.preview_loading = false;
                    self.preview_error = None;
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == res.item_id) {
                        item.original_bytes = res.original_bytes;
                        item.preview_compressed_bytes = Some(res.compressed_bytes);
                        item.preview_format_changed = res.format_changed;
                    }
                    changed = true;
                }
                PreviewEvent::CacheStatsUpdated(stats) => {
                    if self.preview_cache_stats != stats {
                        self.preview_cache_stats = stats;
                        self.sync_settings_window_update_state(cx);
                        changed = true;
                    }
                }
                PreviewEvent::Error {
                    request_id,
                    item_id,
                    error,
                } => {
                    if !is_preview_result_current(
                        self.preview_request_id,
                        request_id,
                        selected_id,
                        item_id,
                    ) {
                        continue;
                    }
                    self.preview_loading = false;
                    self.preview_error = Some(error.clone());
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.status = QueueItemStatus::Error(error);
                    }
                    changed = true;
                }
            }
        }

        if changed {
            cx.notify();
        }
    }

    fn reset_preview_viewport(&mut self) {
        self.zoom_multiplier = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
    }

    /// Schedules a Live Preview job with cancel-and-replace and true trailing-edge debounce.
    /// Pass `debounce_ms == 0` for immediate triggers (selection, preset, format, metadata, toggles)
    /// or `SLIDER_DEBOUNCE_MS` (~150ms) for continuous slider/hex edits.
    fn schedule_preview(&mut self, debounce_ms: u64, cx: &mut Context<Self>) {
        self.preview_request_id = self.preview_request_id.wrapping_add(1);
        self.preview_cancel.store(true, Ordering::Relaxed);
        self.preview_debounce_task = None;

        let Some((item_id, item_path)) = self
            .selected_item()
            .map(|item| (item.id, item.path.clone()))
        else {
            self.preview_original_image = None;
            self.preview_compressed_image = None;
            self.preview_image_width = 0;
            self.preview_image_height = 0;
            self.preview_loading = false;
            self.preview_error = None;
            return;
        };

        let req_id = self.preview_request_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.preview_cancel = cancel.clone();
        self.preview_loading = true;
        self.preview_error = None;

        let request = PreviewRequest {
            request_id: req_id,
            item_id,
            path: item_path,
            settings: self.settings,
            cancel: cancel.clone(),
        };

        if debounce_ms == 0 {
            self.preview_worker.request(request);
        } else {
            // Storing the Task drops any previous pending timer -> true trailing-edge debounce.
            self.preview_debounce_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(debounce_ms))
                    .await;
                let _ = this.update(cx, |view, _cx| {
                    if view.preview_request_id == req_id && !cancel.load(Ordering::Relaxed) {
                        view.preview_worker.request(request);
                    }
                });
            }));
        }
    }

    fn mark_settings_changed(&mut self, debounce_ms: u64, cx: &mut Context<Self>) {
        if self.has_completed_run {
            self.settings_dirty_after_run = true;
        }
        // Invalidate stale per-item live-preview compressed byte counts for non-active items.
        for item in &mut self.queue_items {
            item.preview_compressed_bytes = None;
        }
        self.schedule_preview(debounce_ms, cx);
        cx.notify();
    }

    fn ingest_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.batch_running || paths.is_empty() {
            return;
        }
        self.action_hint = format!("Scanning {} path(s)...", paths.len());
        self.ingestion_worker
            .ingest(paths, self.canonical_paths.clone());
        cx.notify();
    }

    fn open_add_files_dialog(&mut self, cx: &mut Context<Self>) {
        if self.batch_running {
            return;
        }
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("Add Images to Squozi")
                        .add_filter("Supported Images", SUPPORTED_EXTENSIONS)
                        .pick_files()
                })
                .await;
            if let Some(paths) = picked {
                let _ = this.update(cx, |view, cx| view.ingest_paths(paths, cx));
            }
        })
        .detach();
    }

    fn open_add_folder_dialog(&mut self, cx: &mut Context<Self>) {
        if self.batch_running {
            return;
        }
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("Add Folder to Squozi")
                        .pick_folder()
                })
                .await;
            if let Some(dir) = picked {
                let _ = this.update(cx, |view, cx| view.ingest_paths(vec![dir], cx));
            }
        })
        .detach();
    }

    fn open_custom_folder_dialog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("Select Output Folder")
                        .pick_folder()
                })
                .await;
            if let Some(dir) = picked {
                let _ = this.update(cx, |view, cx| {
                    view.saved_custom_folder = Some(dir.clone());
                    view.output_mode = OutputMode::CustomFolder {
                        path: Some(dir),
                        preserve_structure: view.saved_preserve_structure,
                    };
                    if view.has_completed_run {
                        view.settings_dirty_after_run = true;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn clear_queue(&mut self, cx: &mut Context<Self>) {
        if self.batch_running {
            return;
        }
        self.ingestion_worker.cancel_all();
        self.preview_cancel.store(true, Ordering::Relaxed);
        self.preview_debounce_task = None;
        self.preview_request_id = self.preview_request_id.wrapping_add(1);
        self.preview_worker.clear_cache();

        self.queue_items.clear();
        self.canonical_paths.clear();
        self.selected_queue_index = 0;
        self.preview_original_image = None;
        self.preview_compressed_image = None;
        self.preview_image_width = 0;
        self.preview_image_height = 0;
        self.preview_loading = false;
        self.preview_error = None;
        self.has_completed_run = false;
        self.settings_dirty_after_run = false;
        self.last_batch_output_dir = None;
        self.reset_preview_viewport();
        self.action_hint = "Queue cleared".to_string();
        cx.notify();
    }

    fn select_queue_index(&mut self, idx: usize, scroll_into_view: bool, cx: &mut Context<Self>) {
        if idx >= self.queue_items.len() {
            return;
        }
        if self.selected_queue_index != idx || self.preview_original_image.is_none() {
            self.selected_queue_index = idx;
            self.preview_original_image = None;
            self.preview_compressed_image = None;
            self.preview_image_width = 0;
            self.preview_image_height = 0;
            self.reset_preview_viewport();
            if scroll_into_view {
                self.queue_scroll
                    .scroll_to_item(idx, ScrollStrategy::Nearest);
            }
            self.schedule_preview(0, cx);
            cx.notify();
        }
    }

    fn remove_queue_item(&mut self, item_id: u64, cx: &mut Context<Self>) {
        let Some(pos) = self.queue_items.iter().position(|i| i.id == item_id) else {
            return;
        };
        let removed = self.queue_items.remove(pos);
        self.canonical_paths.remove(&removed.canonical_path);

        if self.queue_items.is_empty() {
            self.clear_queue(cx);
            return;
        }

        if pos < self.selected_queue_index {
            self.selected_queue_index -= 1;
        } else if pos == self.selected_queue_index {
            self.selected_queue_index = self.selected_queue_index.min(self.queue_items.len() - 1);
            self.preview_original_image = None;
            self.preview_compressed_image = None;
            self.preview_image_width = 0;
            self.preview_image_height = 0;
            self.reset_preview_viewport();
            self.schedule_preview(0, cx);
        }
        cx.notify();
    }

    fn apply_slider_ratio(
        &mut self,
        target: SliderTarget,
        ratio: f32,
        debounce_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let quality = (1.0 + ratio.clamp(0.0, 1.0) * 99.0).round() as u8;
        match target {
            SliderTarget::Jpeg => {
                if self.settings.resolve_jpeg().quality == quality
                    && self.settings.preset == CompressionPreset::Custom
                {
                    return;
                }
                self.settings.set_jpeg_quality(quality);
            }
            SliderTarget::Png => {
                if self.settings.png.quality == quality
                    && self.settings.preset == CompressionPreset::Custom
                {
                    return;
                }
                self.settings.set_png_quality(quality);
            }
            SliderTarget::Webp => {
                if self.settings.resolve_webp().quality == quality
                    && self.settings.preset == CompressionPreset::Custom
                {
                    return;
                }
                self.settings.set_webp_quality(quality);
            }
        }
        self.mark_settings_changed(debounce_ms, cx);
    }

    /// Applies live-synced settings from `SettingsWindow` while preserving Option 1
    /// New-Session Defaults (active Card 2 session controls are NEVER hijacked).
    pub fn apply_settings_update(&mut self, updated: AppSettings, cx: &mut Context<Self>) {
        let fallbacks_changed = self.settings.fallbacks != updated.fallbacks;
        self.theme_mode = updated.theme_mode;
        self.accent = updated.accent_color;
        self.surface_style = updated.surface_style;
        self.ambient_tint_enabled = updated.ambient_tint;
        self.canvas_tone = updated.canvas_tone;
        self.settings.fallbacks = updated.fallbacks;
        self.saved_preserve_structure = updated.preserve_folder_structure;
        if let OutputMode::CustomFolder {
            preserve_structure, ..
        } = &mut self.output_mode
        {
            *preserve_structure = updated.preserve_folder_structure;
        }
        // Preserve latest tracked window_bounds when SettingsWindow commits unrelated changes.
        let mut updated = updated;
        if updated.remember_window_bounds && updated.window_bounds.is_none() {
            updated.window_bounds = self.app_settings.window_bounds;
        }
        if !updated.remember_window_bounds {
            self.bounds_save_task = None;
            self.bounds_dirty = false;
        }
        self.app_settings = updated;

        if fallbacks_changed {
            let active_is_input_only = self
                .selected_item()
                .is_some_and(|i| matches!(i.input_format, InputFormat::Heic | InputFormat::Bmp));
            if self.settings.output_format == OutputFormat::KeepOriginal && active_is_input_only {
                self.schedule_preview(0, cx);
            }
        }
        cx.notify();
    }

    /// Safely clears the Live Preview `<= 3` `Arc<DecodedImage>` RAM cache.
    pub fn clear_preview_cache(&mut self, cx: &mut Context<Self>) {
        self.preview_worker.clear_cache();
        self.action_hint = "Preview cache cleared".to_string();
        cx.notify();
    }

    /// Triggers a non-blocking Velopack update check on the background updater thread.
    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.update_status,
            UpdateStatus::Checking | UpdateStatus::Downloading { .. }
        ) {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        self.updater_worker.check_for_updates();
        self.sync_settings_window_update_state(cx);
        cx.notify();
    }

    /// Starts downloading the available Velopack update package in the background.
    pub fn download_update(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.update_status, UpdateStatus::UpdateAvailable { .. }) {
            return;
        }
        self.updater_worker.download_update();
        self.sync_settings_window_update_state(cx);
        cx.notify();
    }

    /// Applies the downloaded update and restarts Squozi, strictly blocked while a batch is active.
    pub fn restart_and_apply_update(&mut self, cx: &mut Context<Self>) {
        if !can_restart_for_update(&self.update_status, self.batch_running) {
            self.sync_settings_window_update_state(cx);
            cx.notify();
            return;
        }
        self.updater_worker.apply_and_restart();
    }

    fn apply_updater_events(&mut self, events: Vec<UpdaterEvent>, cx: &mut Context<Self>) {
        let mut changed = false;
        for event in events {
            match event {
                UpdaterEvent::StatusChanged(status) => {
                    if self.update_status != status {
                        self.update_status = status;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.sync_settings_window_update_state(cx);
            cx.notify();
        }
    }

    fn sync_settings_window_update_state(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.settings_window {
            let status = self.update_status.clone();
            let batch_running = self.batch_running;
            let cache_stats = self.preview_cache_stats;
            if handle
                .update(cx, |settings_view, _, cx| {
                    settings_view.sync_runtime_state(status, batch_running, cache_stats, cx);
                })
                .is_err()
            {
                self.settings_window = None;
            }
        }
    }

    fn open_settings_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.settings_window {
            if handle.update(cx, |_, window, _| window.activate()).is_ok() {
                return;
            }
            // Window was closed via Close / Alt+F4; clear stale handle and open fresh.
            self.settings_window = None;
        }

        let bounds = Bounds::centered(
            None,
            size(px(SETTINGS_DEFAULT_WIDTH), px(SETTINGS_DEFAULT_HEIGHT)),
            cx,
        );
        let mut options = WindowOptions::default()
            .window_bounds(WindowBounds::Windowed(bounds))
            .window_min_size(size(px(SETTINGS_MIN_WIDTH), px(SETTINGS_MIN_HEIGHT)))
            .is_resizable(true)
            .is_minimizable(false)
            .titlebar(Some(TitlebarOptions {
                title: Some("Squozi Settings".into()),
                appears_transparent: true,
                ..Default::default()
            }));
        options.show = false;

        let settings = self.app_settings.clone();
        let paths = self.settings_paths.clone();
        let update_status = self.update_status.clone();
        let batch_running = self.batch_running;
        let cache_stats = self.preview_cache_stats;
        let workspace_weak = cx.weak_entity();
        match cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                SettingsView::new(
                    settings,
                    paths,
                    update_status,
                    batch_running,
                    cache_stats,
                    workspace_weak,
                    window,
                    cx,
                )
            })
        }) {
            Ok(handle) => {
                self.settings_window = Some(handle);
            }
            Err(err) => {
                self.action_hint = format!("Failed to open Settings: {err}");
                cx.notify();
            }
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        // When Overwrite Confirmation Modal is open: Escape cancels, Enter MUST NEVER confirm.
        if self.pending_overwrite.is_some() {
            if ev.keystroke.key.as_str() == "escape" {
                self.pending_overwrite = None;
                cx.notify();
            }
            return;
        }

        if self.save_mode_dropdown_open && ev.keystroke.key.as_str() == "escape" {
            self.save_mode_dropdown_open = false;
            cx.notify();
            return;
        }

        if let Some(field) = self.active_text_field {
            let key = ev.keystroke.key.as_str();
            if key == "escape" || key == "enter" {
                self.active_text_field = None;
                cx.notify();
                return;
            }
            if key == "backspace" {
                match field {
                    ActiveTextField::JpegHex => {
                        self.jpeg_hex_draft.pop();
                        if let Some(bg) = AlphaBackground::parse_hex(&self.jpeg_hex_draft) {
                            self.settings.set_jpeg_alpha_background(bg);
                            self.mark_settings_changed(SLIDER_DEBOUNCE_MS, cx);
                            return;
                        }
                    }
                    ActiveTextField::SubfolderName => {
                        self.saved_subfolder_name.pop();
                        self.output_mode = OutputMode::Subfolder {
                            name: self.saved_subfolder_name.clone(),
                        };
                    }
                    ActiveTextField::SuffixName => {
                        self.saved_suffix_name.pop();
                        self.output_mode = OutputMode::Suffix {
                            suffix: self.saved_suffix_name.clone(),
                        };
                    }
                }
                cx.notify();
                return;
            }
            if !ev.keystroke.modifiers.control
                && !ev.keystroke.modifiers.alt
                && let Some(ch) = ev.keystroke.key_char.as_deref()
            {
                for c in ch.chars() {
                    match field {
                        ActiveTextField::JpegHex => {
                            if self.jpeg_hex_draft.len() < 7 && (c == '#' || c.is_ascii_hexdigit())
                            {
                                self.jpeg_hex_draft.push(c.to_ascii_uppercase());
                            }
                        }
                        ActiveTextField::SubfolderName => {
                            if self.saved_subfolder_name.len() < 48 && is_safe_filename_char(c) {
                                self.saved_subfolder_name.push(c);
                            }
                        }
                        ActiveTextField::SuffixName => {
                            if self.saved_suffix_name.len() < 32 && is_safe_filename_char(c) {
                                self.saved_suffix_name.push(c);
                            }
                        }
                    }
                }
                match field {
                    ActiveTextField::JpegHex => {
                        if let Some(bg) = AlphaBackground::parse_hex(&self.jpeg_hex_draft) {
                            self.settings.set_jpeg_alpha_background(bg);
                            self.mark_settings_changed(SLIDER_DEBOUNCE_MS, cx);
                            return;
                        }
                    }
                    ActiveTextField::SubfolderName => {
                        self.output_mode = OutputMode::Subfolder {
                            name: self.saved_subfolder_name.clone(),
                        };
                    }
                    ActiveTextField::SuffixName => {
                        self.output_mode = OutputMode::Suffix {
                            suffix: self.saved_suffix_name.clone(),
                        };
                    }
                }
                cx.notify();
            }
            return;
        }

        let key = ev.keystroke.key.as_str();
        if key == "space"
            && !ev.keystroke.modifiers.modified()
            && !ev.is_held
            && self.panels.preview_visible()
            && !self.queue_items.is_empty()
        {
            self.hold_compare_active = true;
            cx.notify();
        } else if key == "up" && !ev.keystroke.modifiers.modified() && !self.queue_items.is_empty()
        {
            let next = self.selected_queue_index.saturating_sub(1);
            self.select_queue_index(next, true, cx);
        } else if key == "down"
            && !ev.keystroke.modifiers.modified()
            && !self.queue_items.is_empty()
        {
            let next = (self.selected_queue_index + 1).min(self.queue_items.len() - 1);
            self.select_queue_index(next, true, cx);
        }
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
                cx.notify();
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
                cx.notify();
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
                    self.preview_image_width,
                    self.preview_image_height,
                    self.zoom_multiplier,
                );
                let max_x = (scaled_w * 0.48).max(0.0);
                let max_y = (scaled_h * 0.48).max(0.0);
                let dx = f32::from(event.position.x - start_pos.x);
                let dy = f32::from(event.position.y - start_pos.y);
                self.pan_x = (start_pan_x + dx).clamp(-max_x, max_x);
                self.pan_y = (start_pan_y + dy).clamp(-max_y, max_y);
                cx.notify();
            }
            ActiveDrag::QualitySlider { target } => {
                let b = self.slider_bounds.get();
                let w = f32::from(b.size.width);
                if w > 1.0 {
                    let ratio =
                        ((f32::from(event.position.x) - f32::from(b.origin.x)) / w).clamp(0.0, 1.0);
                    self.apply_slider_ratio(target, ratio, SLIDER_DEBOUNCE_MS, cx);
                }
            }
        }
    }

    fn handle_mouse_up(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        if let Some(drag) = self.active_drag.take() {
            if matches!(drag, ActiveDrag::QualitySlider { .. }) {
                // Trigger immediate preview on slider release without waiting for remaining debounce.
                self.schedule_preview(0, cx);
            }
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
            self.preview_image_width,
            self.preview_image_height,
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
            self.preview_image_width,
            self.preview_image_height,
            self.zoom_multiplier,
        );
        let max_mult = 4.0 / fit_scale.max(0.05);
        self.zoom_multiplier = (self.zoom_multiplier * factor).clamp(0.20, max_mult);
        cx.notify();
    }

    fn update_drop_hover(&mut self, inside: bool, cx: &mut Context<Self>) {
        if self.drop_hovering != inside {
            self.drop_hovering = inside;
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
        if self.batch_running {
            self.action_hint = "Cannot add files while a batch is running".to_string();
            cx.notify();
            return;
        }
        if !paths.is_empty() {
            self.ingest_paths(paths.to_vec(), cx);
        } else {
            cx.notify();
        }
    }

    fn resolved_output_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = &self.last_batch_output_dir
            && dir.is_dir()
        {
            return Some(dir.clone());
        }
        if let OutputMode::CustomFolder {
            path: Some(dir), ..
        } = &self.output_mode
            && dir.is_dir()
        {
            return Some(dir.clone());
        }
        if let Some(item) = self.selected_item() {
            let target_fmt = self.settings.resolve_target_format(item.input_format);
            if let Ok(resolved) = resolve_output_target(
                &item.path,
                item.relative_subpath.as_deref(),
                target_fmt,
                &self.output_mode,
            ) && resolved.dir.is_dir()
            {
                return Some(resolved.dir);
            }
        }
        None
    }

    fn open_output_folder(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.resolved_output_dir() else {
            self.action_hint = "No output folder exists yet — run a compression first".to_string();
            cx.notify();
            return;
        };
        let clean_dir = strip_verbatim_prefix(&dir);
        match std::process::Command::new("explorer")
            .arg(&clean_dir)
            .spawn()
        {
            Ok(_) => {
                self.action_hint = format!("Opened {}", clean_dir.display());
            }
            Err(err) => {
                self.action_hint = format!("Failed to open Explorer: {err}");
            }
        }
        cx.notify();
    }

    fn start_or_cancel_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.batch_running {
            if let Some(cancel) = &self.batch_cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            self.action_hint = "Cancelling batch...".to_string();
            cx.notify();
            return;
        }

        if matches!(
            self.output_mode,
            OutputMode::CustomFolder { path: None, .. }
        ) {
            self.action_hint = "Select a Custom Folder in Save Mode before compressing".to_string();
            cx.notify();
            return;
        }

        let statuses: Vec<QueueItemStatus> =
            self.queue_items.iter().map(|i| i.status.clone()).collect();
        let cta = compute_cta_state(
            &statuses,
            self.batch_running,
            self.has_completed_run,
            self.settings_dirty_after_run,
        );
        if !cta.enabled {
            return;
        }

        let id_statuses: Vec<(u64, QueueItemStatus)> = self
            .queue_items
            .iter()
            .map(|i| (i.id, i.status.clone()))
            .collect();
        let target_ids = select_batch_item_ids(&id_statuses, cta.kind);
        if target_ids.is_empty() {
            return;
        }

        if matches!(self.output_mode, OutputMode::Overwrite) {
            let target_set: HashSet<u64> = target_ids.iter().copied().collect();
            self.pending_overwrite = Some(OverwriteSummary::compute(
                &self.queue_items,
                &target_set,
                &self.settings,
            ));
            self.active_text_field = None;
            window.focus(&self.focus_handles.modal_cancel, cx);
            cx.notify();
            return;
        }

        self.execute_batch_run(cta.kind, target_ids, cx);
    }

    fn confirm_overwrite_and_run(&mut self, cx: &mut Context<Self>) {
        self.pending_overwrite = None;
        let statuses: Vec<QueueItemStatus> =
            self.queue_items.iter().map(|i| i.status.clone()).collect();
        let cta = compute_cta_state(
            &statuses,
            self.batch_running,
            self.has_completed_run,
            self.settings_dirty_after_run,
        );
        if !cta.enabled {
            cx.notify();
            return;
        }
        let id_statuses: Vec<(u64, QueueItemStatus)> = self
            .queue_items
            .iter()
            .map(|i| (i.id, i.status.clone()))
            .collect();
        let target_ids = select_batch_item_ids(&id_statuses, cta.kind);
        if !target_ids.is_empty() {
            self.execute_batch_run(cta.kind, target_ids, cx);
        } else {
            cx.notify();
        }
    }

    fn execute_batch_run(
        &mut self,
        cta_kind: CtaKind,
        target_ids: Vec<u64>,
        cx: &mut Context<Self>,
    ) {
        if cta_kind == CtaKind::RecompressAll {
            for item in &mut self.queue_items {
                item.status = QueueItemStatus::Pending;
                item.preview_compressed_bytes = None;
            }
        } else {
            let target_set: HashSet<u64> = target_ids.iter().copied().collect();
            for item in &mut self.queue_items {
                if target_set.contains(&item.id) {
                    item.status = QueueItemStatus::Pending;
                }
            }
        }

        let target_set: HashSet<u64> = target_ids.iter().copied().collect();
        let job_items: Vec<BatchJobItem> = self
            .queue_items
            .iter()
            .filter(|i| target_set.contains(&i.id))
            .map(|i| BatchJobItem {
                id: i.id,
                path: i.path.clone(),
                relative_subpath: i.relative_subpath.clone(),
            })
            .collect();

        let cancel = Arc::new(AtomicBool::new(false));
        self.batch_running = true;
        self.save_mode_dropdown_open = false;
        self.batch_running_flag.store(true, Ordering::SeqCst);
        self.sync_settings_window_update_state(cx);
        self.settings_dirty_after_run = false;
        self.active_text_field = None;
        self.batch_completed = 0;
        self.batch_total = job_items.len();
        self.batch_cancel = Some(cancel.clone());
        self.action_hint = format!("Compressing {} image(s)...", self.batch_total);

        let rx = spawn_batch_run(BatchRunConfig {
            worker_threads: self.app_settings.batch_workers,
            settings: self.settings,
            output_mode: self.output_mode.clone(),
            existing_file_policy: self.app_settings.existing_file_policy,
            items: job_items,
            cancel,
        });

        self.batch_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let rx_clone = rx.clone();
                let batch = cx
                    .background_executor()
                    .spawn(async move { recv_event_batch(&rx_clone) })
                    .await;
                let Some(events) = batch else {
                    break;
                };
                let keep_going = this
                    .update(cx, |view, cx| {
                        view.apply_batch_events(events, cx);
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn apply_batch_events(&mut self, events: Vec<BatchEvent>, cx: &mut Context<Self>) {
        let mut changed = false;

        for event in events {
            match event {
                BatchEvent::ItemStarted { item_id } => {
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.status = QueueItemStatus::Compressing;
                        changed = true;
                    }
                }
                BatchEvent::ItemFinished {
                    item_id,
                    status,
                    original_bytes,
                    compressed_bytes,
                    format_changed,
                    output_path,
                } => {
                    self.batch_completed = self.batch_completed.saturating_add(1);
                    if let Some(ref p) = output_path
                        && let Some(parent) = p.parent()
                    {
                        self.last_batch_output_dir = Some(parent.to_path_buf());
                    }
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.status = status;
                        item.original_bytes = original_bytes;
                        item.preview_compressed_bytes = Some(compressed_bytes);
                        item.preview_format_changed = format_changed;
                        changed = true;
                    }
                }
                BatchEvent::ItemCancelled { item_id } => {
                    self.batch_completed = self.batch_completed.saturating_add(1);
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.status = QueueItemStatus::Cancelled;
                        changed = true;
                    }
                }
                BatchEvent::ItemFailed { item_id, error } => {
                    self.batch_completed = self.batch_completed.saturating_add(1);
                    if let Some(item) = self.queue_items.iter_mut().find(|i| i.id == item_id) {
                        item.status = QueueItemStatus::Error(error);
                        changed = true;
                    }
                }
                BatchEvent::BatchComplete {
                    total,
                    succeeded,
                    optimized,
                    written_count,
                    cancelled,
                    failed,
                    total_original_bytes,
                    total_output_bytes,
                    last_output_dir,
                } => {
                    self.batch_running = false;
                    self.batch_running_flag.store(false, Ordering::SeqCst);
                    self.sync_settings_window_update_state(cx);
                    self.batch_cancel = None;
                    self.batch_task = None;
                    self.has_completed_run = true;
                    if let Some(dir) = last_output_dir.clone() {
                        self.last_batch_output_dir = Some(dir);
                    }
                    if self.app_settings.open_output_after_batch
                        && cancelled == 0
                        && written_count > 0
                        && let Some(dir) = last_output_dir
                    {
                        let clean = strip_verbatim_prefix(&dir);
                        let _ = std::process::Command::new("explorer").arg(&clean).spawn();
                    }
                    self.action_hint = format_batch_summary(
                        total,
                        succeeded,
                        optimized,
                        cancelled,
                        failed,
                        total_original_bytes,
                        total_output_bytes,
                    );
                    changed = true;
                }
            }
        }

        if changed {
            cx.notify();
        }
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

        let active_item = self.selected_item();
        let active_filename = active_item.map(|i| i.filename.as_str()).unwrap_or("");
        let active_orig_str = active_item
            .map(|i| format_bytes(i.original_bytes))
            .unwrap_or_default();
        let (active_comp_str, active_delta_str, active_summary_str) =
            if let Some(item) = active_item {
                if let Some(comp_bytes) = item.preview_compressed_bytes {
                    let comp = format_bytes(comp_bytes);
                    let (delta, _) = format_savings_delta(
                        item.original_bytes,
                        comp_bytes,
                        item.preview_format_changed,
                    );
                    let summary = format!("{active_orig_str} → {comp}");
                    (Some(comp), Some(delta), summary)
                } else {
                    (None, None, active_orig_str.clone())
                }
            } else {
                (None, None, String::new())
            };

        let queue_visible = self.panels.queue_visible();
        let preview_visible = self.panels.preview_visible();

        let card1_top_bar = render_card1_top_bar(Card1TopBarProps {
            theme: &theme,
            card1_width: card1_w,
            queue_visible,
            queue_count: self.queue_items.len(),
            queue_view_mode: self.queue_view_mode,
            batch_running: self.batch_running,
            active_filename,
            active_size_summary: &active_summary_str,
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
                cx.notify();
            })),
            on_clear_or_restore: Box::new(cx.listener(|this, _, _, cx| this.clear_queue(cx))),
            on_add_files: Box::new(cx.listener(|this, _, _, cx| this.open_add_files_dialog(cx))),
            on_add_folder: Box::new(cx.listener(|this, _, _, cx| this.open_add_folder_dialog(cx))),
        });

        let card1_body = if self.queue_items.is_empty() {
            // Clean centered Empty State inviting Drag & Drop or + Add Files / + Add Folder.
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .p(px(28.))
                .child(
                    div()
                        .size(px(52.))
                        .rounded(px(14.))
                        .bg(theme.accent_soft_tint)
                        .border_1()
                        .border_color(theme.accent_border_tint)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::UploadSimple, 24.0, theme.accent_core)),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(TEXT_SECTION))
                        .text_color(theme.text_primary)
                        .child("Drop images or folders here"),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(theme.text_muted)
                        .text_center()
                        .child("Supports JPEG, PNG, WebP, BMP, and HEIC/HEIF — 100% offline"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .pt(px(4.))
                        .child(
                            button(
                                &theme,
                                "empty-add-files",
                                ButtonKind::Glass,
                                Some(Icon::FilePlus),
                                Some("+ Add Files".into()),
                                None,
                            )
                            .h(px(32.))
                            .px(px(12.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_add_files_dialog(cx);
                            })),
                        )
                        .child(
                            button(
                                &theme,
                                "empty-add-folder",
                                ButtonKind::Glass,
                                Some(Icon::FolderPlus),
                                Some("+ Add Folder".into()),
                                None,
                            )
                            .h(px(32.))
                            .px(px(12.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_add_folder_dialog(cx);
                            })),
                        ),
                )
        } else {
            let mut body = div()
                .relative()
                .flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex_row();

            if queue_visible {
                let output_available = self.resolved_output_dir().is_some();
                let queue_pane = render_queue_pane(QueuePaneProps {
                    theme: &theme,
                    items: &self.queue_items,
                    settings: &self.settings,
                    selected_index: self.selected_queue_index,
                    view_mode: self.queue_view_mode,
                    batch_running: self.batch_running,
                    output_available,
                    scroll_handle: &self.queue_scroll,
                    output_folder_focus: &self.focus_handles.q_output_folder,
                    on_select_item: Box::new(cx.listener(|this, idx, window, cx| {
                        this.active_text_field = None;
                        window.focus(&this.focus_handles.root, cx);
                        this.select_queue_index(*idx, false, cx);
                    })),
                    on_remove_item: Box::new(cx.listener(|this, id, _, cx| {
                        if !this.batch_running {
                            this.remove_queue_item(*id, cx);
                        }
                    })),
                    on_open_output_folder: Box::new(cx.listener(|this, _, _, cx| {
                        this.open_output_folder(cx);
                    })),
                });

                let mut queue_col = div().h_full().min_w_0();
                if preview_visible {
                    queue_col = queue_col.w(px(self.queue_width)).flex_none();
                } else {
                    queue_col = queue_col.flex_1();
                }
                body = body.child(queue_col.child(queue_pane));
            }

            if queue_visible && preview_visible {
                let hover_accent = theme.accent_core;
                let current_q_width = self.queue_width;
                let splitter_dragging =
                    matches!(self.active_drag, Some(ActiveDrag::Splitter { .. }));
                body = body.child(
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
                    original_image: self.preview_original_image.as_ref(),
                    compressed_image: self.preview_compressed_image.as_ref(),
                    image_width: self.preview_image_width,
                    image_height: self.preview_image_height,
                    has_alpha: self.preview_has_alpha,
                    is_loading: self.preview_loading,
                    error_message: self.preview_error.as_deref(),
                    active_original_size: &active_orig_str,
                    active_compressed_size: active_comp_str.as_deref(),
                    active_delta_label: active_delta_str.as_deref(),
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
                        this.active_text_field = None;
                        window.focus(&this.focus_handles.root, cx);
                        this.active_drag = Some(ActiveDrag::PreviewPan {
                            start_pos: *pos,
                            start_pan_x: current_pan_x,
                            start_pan_y: current_pan_y,
                        });
                    })),
                    on_split_start: Box::new(cx.listener(
                        move |this, pos: &Point<Pixels>, _, _| {
                            this.active_drag = Some(ActiveDrag::PreviewSplit {
                                start_x: f32::from(pos.x),
                                start_ratio: current_split,
                            });
                        },
                    )),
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
                        this.reset_preview_viewport();
                        cx.notify();
                    })),
                });

                body = body.child(div().flex_1().min_w_0().h_full().child(preview_pane));
            }
            body
        };

        let mut card1_shell = div()
            .id("card1-drop-zone")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .on_drag_move::<ExternalPaths>(cx.listener(
                |this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let inside = event.bounds.contains(&event.event.position);
                    this.update_drop_hover(inside, cx);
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
                            .child(icon(Icon::UploadSimple, 24.0, theme.accent_core))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(TEXT_SECTION))
                                    .text_color(theme.text_primary)
                                    .child("Drop images or folders to add to Queue"),
                            ),
                    ),
            );
        }

        let statuses: Vec<QueueItemStatus> =
            self.queue_items.iter().map(|i| i.status.clone()).collect();
        let cta_state = compute_cta_state(
            &statuses,
            self.batch_running,
            self.has_completed_run,
            self.settings_dirty_after_run,
        );

        let active_slider_target = match self.active_drag {
            Some(ActiveDrag::QualitySlider { target }) => Some(target),
            _ => None,
        };
        let card2_content = render_compression_controls(
            Box::new(CompressionControlsProps {
                theme: &theme,
                settings: &self.settings,
                custom_codec_tab: self.custom_codec_tab,
                output_mode: &self.output_mode,
                cta_state: &cta_state,
                batch_running: self.batch_running,
                batch_completed: self.batch_completed,
                batch_total: self.batch_total,
                update_available: self.update_status.has_pending_update(),
                action_hint: &self.action_hint,
                active_text_field: self.active_text_field,
                jpeg_hex_draft: &self.jpeg_hex_draft,
                slider_bounds: self.slider_bounds.clone(),
                active_slider_target,
                anim_states: &self.control_anims,
                save_mode_dropdown_open: self.save_mode_dropdown_open && !self.batch_running,
                save_mode_trigger_bounds: self.save_mode_trigger_bounds.clone(),
                settings_focus: &self.focus_handles.tb_settings,
                cta_focus: &self.focus_handles.cta,
                on_settings: Box::new(cx.listener(|this, _, _, cx| {
                    this.save_mode_dropdown_open = false;
                    this.open_settings_window(cx);
                })),
                on_output_format: Box::new(cx.listener(|this, fmt, _, cx| {
                    let from = match this.settings.output_format {
                        OutputFormat::KeepOriginal => 0,
                        OutputFormat::Jpeg => 1,
                        OutputFormat::Png => 2,
                        OutputFormat::Webp => 3,
                    };
                    let to = match fmt {
                        OutputFormat::KeepOriginal => 0,
                        OutputFormat::Jpeg => 1,
                        OutputFormat::Png => 2,
                        OutputFormat::Webp => 3,
                    };
                    this.record_anim(ANIM_SEG_FORMAT, from, to);
                    this.active_text_field = None;
                    this.save_mode_dropdown_open = false;
                    this.settings.output_format = *fmt;
                    this.mark_settings_changed(0, cx);
                })),
                on_preset: Box::new(cx.listener(|this, preset, _, cx| {
                    let from = match this.settings.preset {
                        CompressionPreset::Quality => 0,
                        CompressionPreset::Balanced => 1,
                        CompressionPreset::Smallest => 2,
                        CompressionPreset::Custom => 3,
                    };
                    let to = match preset {
                        CompressionPreset::Quality => 0,
                        CompressionPreset::Balanced => 1,
                        CompressionPreset::Smallest => 2,
                        CompressionPreset::Custom => 3,
                    };
                    this.record_anim(ANIM_SEG_PRESET, from, to);
                    this.active_text_field = None;
                    this.save_mode_dropdown_open = false;
                    this.settings.apply_preset(*preset);
                    this.mark_settings_changed(0, cx);
                })),
                on_custom_codec_tab: Box::new(cx.listener(|this, tab, _, cx| {
                    let from = match this.custom_codec_tab {
                        TargetFormat::Jpeg => 0,
                        TargetFormat::Png => 1,
                        TargetFormat::Webp => 2,
                    };
                    let to = match tab {
                        TargetFormat::Jpeg => 0,
                        TargetFormat::Png => 1,
                        TargetFormat::Webp => 2,
                    };
                    this.record_anim(ANIM_SEG_CODEC_TAB, from, to);
                    this.custom_codec_tab = *tab;
                    cx.notify();
                })),
                on_slider_start: Box::new(cx.listener(|this, (target, ratio), window, cx| {
                    this.active_text_field = None;
                    this.save_mode_dropdown_open = false;
                    window.focus(&this.focus_handles.root, cx);
                    this.active_drag = Some(ActiveDrag::QualitySlider { target: *target });
                    this.apply_slider_ratio(*target, *ratio, SLIDER_DEBOUNCE_MS, cx);
                })),
                on_jpeg_progressive: Box::new(cx.listener(|this, val, _, cx| {
                    let from = usize::from(this.settings.resolve_jpeg().progressive);
                    this.record_anim(ANIM_TOGGLE_JPEG_PROGRESSIVE, from, usize::from(*val));
                    this.settings.set_jpeg_progressive(*val);
                    this.mark_settings_changed(0, cx);
                })),
                on_jpeg_subsampling: Box::new(cx.listener(|this, sub, _, cx| {
                    let from = usize::from(
                        this.settings.resolve_jpeg().subsampling
                            == squozi_core::ChromaSubsampling::Yuv444,
                    );
                    let to = usize::from(*sub == squozi_core::ChromaSubsampling::Yuv444);
                    this.record_anim(ANIM_SEG_JPEG_CHROMA, from, to);
                    this.settings.set_jpeg_subsampling(*sub);
                    this.mark_settings_changed(0, cx);
                })),
                on_jpeg_alpha_bg: Box::new(cx.listener(|this, bg, _, cx| {
                    let from = match this.settings.resolve_jpeg().alpha_background {
                        AlphaBackground::White => 0,
                        AlphaBackground::Black => 1,
                        AlphaBackground::Custom { .. } => 2,
                    };
                    let to = match bg {
                        AlphaBackground::White => 0,
                        AlphaBackground::Black => 1,
                        AlphaBackground::Custom { .. } => 2,
                    };
                    this.record_anim(ANIM_SEG_JPEG_MATTE, from, to);
                    this.settings.set_jpeg_alpha_background(*bg);
                    if matches!(bg, AlphaBackground::Custom { .. }) {
                        this.jpeg_hex_draft = bg.to_hex_string();
                    } else {
                        this.active_text_field = None;
                    }
                    this.mark_settings_changed(0, cx);
                })),
                on_png_lossy: Box::new(cx.listener(|this, val, _, cx| {
                    let from = match this.settings.preset {
                        CompressionPreset::Smallest => 1,
                        CompressionPreset::Quality | CompressionPreset::Balanced => 0,
                        CompressionPreset::Custom => usize::from(this.settings.png.lossy),
                    };
                    this.record_anim(ANIM_TOGGLE_PNG_LOSSY, from, usize::from(*val));
                    this.settings.set_png_lossy(*val);
                    this.mark_settings_changed(0, cx);
                })),
                on_png_effort: Box::new(cx.listener(|this, effort, _, cx| {
                    let current_effort = match this.settings.preset {
                        CompressionPreset::Quality | CompressionPreset::Smallest => {
                            squozi_core::PngEffort::Balanced
                        }
                        CompressionPreset::Balanced => squozi_core::PngEffort::Max,
                        CompressionPreset::Custom => this.settings.png.effort,
                    };
                    let eff_idx = |e: squozi_core::PngEffort| match e {
                        squozi_core::PngEffort::Fast => 0,
                        squozi_core::PngEffort::Balanced => 1,
                        squozi_core::PngEffort::Max => 2,
                    };
                    this.record_anim(
                        ANIM_SEG_PNG_EFFORT,
                        eff_idx(current_effort),
                        eff_idx(*effort),
                    );
                    this.settings.set_png_effort(*effort);
                    this.mark_settings_changed(0, cx);
                })),
                on_png_dithering: Box::new(cx.listener(|this, val, _, cx| {
                    let from = match this.settings.preset {
                        CompressionPreset::Smallest => 1,
                        _ => usize::from(this.settings.png.dithering),
                    };
                    this.record_anim(ANIM_TOGGLE_PNG_DITHERING, from, usize::from(*val));
                    this.settings.set_png_dithering(*val);
                    this.mark_settings_changed(0, cx);
                })),
                on_webp_lossless: Box::new(cx.listener(|this, val, _, cx| {
                    let from = usize::from(this.settings.resolve_webp().lossless);
                    this.record_anim(ANIM_TOGGLE_WEBP_LOSSLESS, from, usize::from(*val));
                    this.settings.set_webp_lossless(*val);
                    this.mark_settings_changed(0, cx);
                })),
                on_webp_effort: Box::new(cx.listener(|this, effort, _, cx| {
                    let current_effort = match this.settings.preset {
                        CompressionPreset::Quality | CompressionPreset::Balanced => {
                            squozi_core::WebpEffort::Balanced
                        }
                        CompressionPreset::Smallest => squozi_core::WebpEffort::Max,
                        CompressionPreset::Custom => this.settings.webp.effort,
                    };
                    let eff_idx = |e: squozi_core::WebpEffort| match e {
                        squozi_core::WebpEffort::Fast => 0,
                        squozi_core::WebpEffort::Balanced => 1,
                        squozi_core::WebpEffort::Max => 2,
                    };
                    this.record_anim(
                        ANIM_SEG_WEBP_EFFORT,
                        eff_idx(current_effort),
                        eff_idx(*effort),
                    );
                    this.settings.set_webp_effort(*effort);
                    this.mark_settings_changed(0, cx);
                })),
                on_metadata_mode: Box::new(cx.listener(|this, mode, _, cx| {
                    let meta_idx = |m: squozi_core::MetadataMode| match m {
                        squozi_core::MetadataMode::StripGps => 0,
                        squozi_core::MetadataMode::StripAll => 1,
                        squozi_core::MetadataMode::KeepAll => 2,
                    };
                    this.record_anim(
                        ANIM_SEG_METADATA,
                        meta_idx(this.settings.metadata_mode),
                        meta_idx(*mode),
                    );
                    this.settings.metadata_mode = *mode;
                    this.mark_settings_changed(0, cx);
                })),
                on_toggle_save_mode_dropdown: Box::new(cx.listener(|this, _, _, cx| {
                    if !this.batch_running {
                        this.active_text_field = None;
                        this.save_mode_dropdown_open = !this.save_mode_dropdown_open;
                        cx.notify();
                    }
                })),
                on_browse_custom_folder: Box::new(cx.listener(|this, _, _, cx| {
                    this.save_mode_dropdown_open = false;
                    this.open_custom_folder_dialog(cx);
                })),
                on_toggle_preserve_structure: Box::new(cx.listener(|this, _, _, cx| {
                    let from = usize::from(this.saved_preserve_structure);
                    this.saved_preserve_structure = !this.saved_preserve_structure;
                    this.record_anim(
                        ANIM_TOGGLE_PRESERVE_STRUCTURE,
                        from,
                        usize::from(this.saved_preserve_structure),
                    );
                    if let OutputMode::CustomFolder {
                        preserve_structure, ..
                    } = &mut this.output_mode
                    {
                        *preserve_structure = this.saved_preserve_structure;
                    }
                    cx.notify();
                })),
                on_focus_text_field: Box::new(cx.listener(|this, field, window, cx| {
                    this.active_text_field = *field;
                    this.save_mode_dropdown_open = false;
                    window.focus(&this.focus_handles.root, cx);
                    cx.notify();
                })),
                on_cta: Box::new(cx.listener(|this, _, window, cx| {
                    this.save_mode_dropdown_open = false;
                    this.start_or_cancel_batch(window, cx);
                })),
            }),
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

        let mut root = div()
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
                this.handle_key_down(ev, cx);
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
            // Layer 0 full-window ambient canvas (2-texel edge-clamped padding).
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
            .child(card2);

        if self.save_mode_dropdown_open && !self.batch_running {
            root = root.child(render_save_mode_dropdown_menu(
                &theme,
                self.output_mode.kind(),
                self.save_mode_trigger_bounds.get(),
                vp_size,
                Box::new(cx.listener(|this, kind: &OutputModeKind, _, cx| {
                    this.active_text_field = None;
                    this.save_mode_dropdown_open = false;
                    this.output_mode = match kind {
                        OutputModeKind::Subfolder => OutputMode::Subfolder {
                            name: this.saved_subfolder_name.clone(),
                        },
                        OutputModeKind::Suffix => OutputMode::Suffix {
                            suffix: this.saved_suffix_name.clone(),
                        },
                        OutputModeKind::CustomFolder => OutputMode::CustomFolder {
                            path: this.saved_custom_folder.clone(),
                            preserve_structure: this.saved_preserve_structure,
                        },
                        OutputModeKind::Overwrite => OutputMode::Overwrite,
                    };
                    if this.has_completed_run {
                        this.settings_dirty_after_run = true;
                    }
                    cx.notify();
                })),
                Box::new(cx.listener(|this, _, _, cx| {
                    this.save_mode_dropdown_open = false;
                    cx.notify();
                })),
            ));
        }

        if let Some(summary) = &self.pending_overwrite {
            root = root.child(render_overwrite_modal(OverwriteModalProps {
                theme: &theme,
                summary,
                cancel_focus: &self.focus_handles.modal_cancel,
                on_cancel: Box::new(cx.listener(|this, _, window, cx| {
                    this.pending_overwrite = None;
                    window.focus(&this.focus_handles.root, cx);
                    cx.notify();
                })),
                on_confirm: Box::new(cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handles.root, cx);
                    this.confirm_overwrite_and_run(cx);
                })),
            }));
        }

        root
    }
}

fn is_safe_filename_char(c: char) -> bool {
    !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

fn format_ingestion_summary(
    added: usize,
    skipped_duplicates: usize,
    skipped_unsupported: usize,
) -> String {
    let mut parts = vec![format!(
        "Added {added} {}",
        if added == 1 { "image" } else { "images" }
    )];
    if skipped_duplicates > 0 {
        parts.push(format!("{skipped_duplicates} duplicate(s) skipped"));
    }
    if skipped_unsupported > 0 {
        parts.push(format!("{skipped_unsupported} unsupported skipped"));
    }
    parts.join(" · ")
}

fn format_batch_summary(
    total: usize,
    succeeded: usize,
    optimized: usize,
    cancelled: usize,
    failed: usize,
    total_original_bytes: u64,
    total_output_bytes: u64,
) -> String {
    if cancelled > 0 {
        return format!(
            "Cancelled · {} done, {} cancelled",
            succeeded + optimized,
            cancelled
        );
    }
    if failed > 0 && succeeded + optimized == 0 {
        return format!("Failed ({failed}/{total} errors)");
    }
    let saved_str = if total_original_bytes > total_output_bytes && total_original_bytes > 0 {
        let saved = total_original_bytes - total_output_bytes;
        let pct = ((saved as f64 / total_original_bytes as f64) * 100.0).round() as u64;
        format!("Saved {} (-{pct}%)", format_bytes(saved))
    } else {
        format!("Processed {} of {total}", succeeded + optimized)
    };
    if failed > 0 {
        format!("{saved_str} · {failed} failed")
    } else if optimized > 0 && succeeded == 0 {
        format!("Already optimized ({optimized})")
    } else {
        saved_str
    }
}
