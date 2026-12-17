//! Virtualized frameless Queue Pane (Card View `60px` & Compact List View `36px`)
//! sitting directly on Card 1's glass surface with subtle inset item dividers and a flat
//! bottom footer (`2B`) housing the `ButtonKind::Glass` `Output` button.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Div, FocusHandle, FontWeight, ObjectFit, RenderImage, UniformListScrollHandle, div, img,
    prelude::*, px, uniform_list,
};
use squozi_core::{
    CompressionSettings, InputFormat, QueueItemStatus, QueueViewMode, format_bytes,
    format_savings_delta,
};

use crate::ui::UiCallback;
use crate::ui::icons::{Icon, icon};
use crate::ui::primitives::{ButtonKind, badge, button, disabled_button};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_MICRO, RADIUS_BADGE, RADIUS_CONTROL,
    RADIUS_ITEM, TEXT_BODY, TEXT_CONTROL, TEXT_MICRO, TEXT_SECTION, Theme, tabular_nums,
    transparent, with_alpha,
};

const QUEUE_FOOTER_HEIGHT: f32 = 40.0;
const CARD_ROW_HEIGHT: f32 = 60.0;
const COMPACT_ROW_HEIGHT: f32 = 36.0;

/// Real ingested item in the compression queue.
#[derive(Clone)]
pub struct QueueItem {
    pub id: u64,
    pub path: PathBuf,
    pub canonical_path: PathBuf,
    pub filename: String,
    /// Relative path inside a dropped/picked folder (consumed by `Preserve Folder Structure`).
    pub relative_subpath: Option<PathBuf>,
    pub input_format: InputFormat,
    pub original_bytes: u64,
    pub preview_compressed_bytes: Option<u64>,
    pub preview_format_changed: bool,
    pub status: QueueItemStatus,
    pub thumbnail: Option<Arc<RenderImage>>,
}

/// Semantic badge style for a Queue row.
enum QueueRowBadge {
    None,
    Compressing,
    Saved(String),
    Optimized,
    Cancelled,
    Error,
}

impl QueueItem {
    /// Returns an explicit conversion badge (e.g. `"HEIC → JPEG"`) whenever the resolved
    /// output format differs from `input_format`.
    #[must_use]
    pub fn conversion_badge(&self, settings: &CompressionSettings) -> Option<String> {
        let target = settings.resolve_target_format(self.input_format);
        if self.input_format.as_target_format() == Some(target) {
            None
        } else {
            Some(format!(
                "{} → {}",
                self.input_format.display_name(),
                target.display_name()
            ))
        }
    }

    /// Returns `(size_summary, badge_kind, is_error_text)`.
    fn status_display(&self) -> (String, QueueRowBadge, bool) {
        let orig = format_bytes(self.original_bytes);
        match &self.status {
            QueueItemStatus::Compressing => (orig, QueueRowBadge::Compressing, false),
            QueueItemStatus::Cancelled => (orig, QueueRowBadge::Cancelled, false),
            QueueItemStatus::Error(msg) => (msg.clone(), QueueRowBadge::Error, true),
            QueueItemStatus::Optimized => (orig, QueueRowBadge::Optimized, false),
            QueueItemStatus::Done | QueueItemStatus::Pending => {
                if let Some(comp_bytes) = self.preview_compressed_bytes {
                    let comp = format_bytes(comp_bytes);
                    let (delta, is_opt) = format_savings_delta(
                        self.original_bytes,
                        comp_bytes,
                        self.preview_format_changed,
                    );
                    let kind = if is_opt {
                        QueueRowBadge::Optimized
                    } else {
                        QueueRowBadge::Saved(delta)
                    };
                    (format!("{orig} → {comp}"), kind, false)
                } else {
                    (orig, QueueRowBadge::None, false)
                }
            }
        }
    }
}

pub struct QueuePaneProps<'a> {
    pub theme: &'a Theme,
    pub items: &'a [QueueItem],
    pub settings: &'a CompressionSettings,
    pub selected_index: usize,
    pub view_mode: QueueViewMode,
    pub batch_running: bool,
    pub output_available: bool,
    pub scroll_handle: &'a UniformListScrollHandle,
    pub output_folder_focus: &'a FocusHandle,
    pub on_select_item: UiCallback<usize>,
    pub on_remove_item: UiCallback<u64>,
    pub on_open_output_folder: UiCallback,
}

/// Renders the frameless Queue list + flat bottom footer (`2B`) inside Card 1.
#[must_use]
pub fn render_queue_pane(props: QueuePaneProps<'_>) -> Div {
    let t = props.theme;
    let total_count = props.items.len();
    let on_open_output_folder = props.on_open_output_folder;

    let body = if total_count == 0 {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .p(px(20.))
            .child(
                div()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(TEXT_SECTION))
                    .text_color(t.text_primary)
                    .child("No images queued"),
            )
            .child(
                div()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_CONTROL))
                    .text_color(t.text_muted)
                    .text_center()
                    .child("Drop files or folders here, or click + Add Files"),
            )
            .into_any_element()
    } else {
        let rows: Vec<QueueItem> = props.items.to_vec();
        let theme = t.clone();
        let settings = *props.settings;
        let selected_index = props.selected_index;
        let view_mode = props.view_mode;
        let batch_running = props.batch_running;
        let on_select = Rc::new(props.on_select_item);
        let on_remove = Rc::new(props.on_remove_item);
        uniform_list(
            "queue-uniform-list",
            total_count,
            move |range, _window, _cx| {
                range
                    .filter_map(|idx| rows.get(idx).map(|row| (idx, row)))
                    .map(|(idx, row)| {
                        render_queue_row(
                            &theme,
                            &settings,
                            idx,
                            row,
                            idx == selected_index,
                            idx + 1 < total_count,
                            view_mode,
                            batch_running,
                            on_select.clone(),
                            on_remove.clone(),
                        )
                    })
                    .collect()
            },
        )
        .track_scroll(props.scroll_handle)
        .w_full()
        .flex_1()
        .min_h_0()
        .pt(px(4.))
        .into_any_element()
    };

    let count_suffix = if total_count == 1 {
        " image"
    } else {
        " images"
    };

    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .h(px(QUEUE_FOOTER_HEIGHT))
        .px(px(12.))
        .flex_none()
        .bg(transparent())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_muted)
                .whitespace_nowrap()
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .child(total_count.to_string()),
                )
                .child(div().font_family(FONT_UI).child(count_suffix)),
        )
        .child(if props.output_available {
            button(
                t,
                "q-open-output",
                ButtonKind::Glass,
                Some(Icon::FolderOpen),
                Some("Output".into()),
                Some(props.output_folder_focus),
            )
            .h(px(28.))
            .px(px(8.))
            .on_click(move |_, window, cx| on_open_output_folder(&(), window, cx))
        } else {
            disabled_button(
                t,
                "q-open-output",
                Some(Icon::FolderOpen),
                Some("Output".into()),
                false,
            )
        });

    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(transparent())
        .child(body)
        .child(footer)
}

#[allow(clippy::too_many_arguments)]
fn render_queue_row(
    t: &Theme,
    settings: &CompressionSettings,
    idx: usize,
    row: &QueueItem,
    selected: bool,
    show_divider: bool,
    mode: QueueViewMode,
    batch_running: bool,
    on_select: Rc<UiCallback<usize>>,
    on_remove: Rc<UiCallback<u64>>,
) -> Div {
    let is_card = mode == QueueViewMode::Card;
    let outer_h = if is_card {
        CARD_ROW_HEIGHT
    } else {
        COMPACT_ROW_HEIGHT
    };
    let row_hover = t.queue_row_hover;
    let item_id = row.id;

    let conversion_badge = row.conversion_badge(settings);
    let (size_summary, badge_kind, is_error) = row.status_display();

    let status_badge: Option<Div> = match badge_kind {
        QueueRowBadge::None => None,
        QueueRowBadge::Compressing => Some(badge(
            t,
            "Compressing",
            t.accent_core,
            t.accent_soft_tint,
            false,
            false,
        )),
        QueueRowBadge::Saved(delta) => Some(badge(
            t,
            delta,
            t.status_saved,
            t.status_saved_pill,
            false,
            true,
        )),
        QueueRowBadge::Optimized => Some(badge(
            t,
            "Optimized",
            t.status_optimized,
            t.status_optimized_pill,
            false,
            false,
        )),
        QueueRowBadge::Cancelled => Some(badge(
            t,
            "Cancelled",
            t.status_warning,
            with_alpha(t.status_warning, 0.14),
            false,
            false,
        )),
        QueueRowBadge::Error => Some(badge(
            t,
            "Error",
            t.status_error,
            t.status_error_pill,
            false,
            false,
        )),
    };

    let thumb_size = if is_card { 40.0 } else { 22.0 };
    let thumb_radius = if is_card { RADIUS_BADGE } else { 4.0 };
    let mut thumb_box = div()
        .flex_none()
        .size(px(thumb_size))
        .rounded(px(thumb_radius))
        .overflow_hidden()
        .bg(t.surface_subtle)
        .border_1()
        .border_color(t.border_hairline)
        .flex()
        .items_center()
        .justify_center();
    if let Some(thumb) = &row.thumbnail {
        thumb_box = thumb_box.child(img(thumb.clone()).size_full().object_fit(ObjectFit::Cover));
    } else {
        thumb_box = thumb_box.child(icon(
            Icon::Image,
            if is_card { 16.0 } else { 12.0 },
            t.text_muted,
        ));
    }

    let remove_hover = t.surface_hover;
    let remove_fg = t.text_muted;
    let remove_btn = div()
        .id(("q-remove", item_id as usize))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(move |s| s.bg(remove_hover))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_remove(&item_id, window, cx);
        })
        .child(icon(Icon::Close, 11.0, remove_fg));

    let mut inner = div()
        .id(("queue-row", idx))
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(if is_card { 54.0 } else { 32.0 }))
        .px(px(10.))
        .gap(px(if is_card { 10.0 } else { 8.0 }))
        .overflow_hidden()
        .rounded(px(if is_card { RADIUS_ITEM } else { RADIUS_CONTROL }))
        .border_1()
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
        .cursor_pointer()
        .on_click(move |_, window, cx| on_select(&idx, window, cx));

    if !selected {
        inner = inner.hover(move |s| s.bg(row_hover));
    } else {
        let bar_inset = if is_card { 8.0 } else { 5.0 };
        inner = inner.child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(bar_inset))
                .bottom(px(bar_inset))
                .w(px(2.5))
                .rounded(px(2.))
                .bg(t.accent_core),
        );
    }

    inner = inner.child(thumb_box);

    if is_card {
        let mut top_line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_BODY))
                    .line_height(px(LINE_HEIGHT_BODY))
                    .text_color(t.text_primary)
                    .truncate()
                    .child(row.filename.clone()),
            );
        if let Some(conv) = conversion_badge {
            top_line = top_line.child(badge(
                t,
                conv,
                t.text_secondary,
                t.surface_subtle,
                true,
                false,
            ));
        }
        if !batch_running {
            top_line = top_line.child(remove_btn);
        }

        let mut bottom_line = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(if is_error { FONT_UI } else { FONT_NUM })
                    .font_features(tabular_nums())
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_MICRO))
                    .line_height(px(LINE_HEIGHT_MICRO))
                    .text_color(if is_error {
                        t.status_error
                    } else {
                        t.text_secondary
                    })
                    .truncate()
                    .child(size_summary),
            );
        if let Some(sb) = status_badge {
            bottom_line = bottom_line.child(sb);
        }

        inner = inner.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(2.))
                .child(top_line)
                .child(bottom_line),
        );
    } else {
        inner = inner.child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_BODY))
                .line_height(px(LINE_HEIGHT_BODY))
                .text_color(t.text_primary)
                .truncate()
                .child(row.filename.clone()),
        );
        if let Some(conv) = conversion_badge {
            inner = inner.child(badge(
                t,
                conv,
                t.text_secondary,
                t.surface_subtle,
                true,
                false,
            ));
        }
        if let Some(sb) = status_badge {
            inner = inner.child(sb);
        }
        if !batch_running {
            inner = inner.child(remove_btn);
        }
    }

    let mut wrapper = div()
        .relative()
        .flex()
        .flex_col()
        .justify_center()
        .w_full()
        .h(px(outer_h))
        .px(px(8.))
        .bg(transparent())
        .child(inner);

    if show_divider {
        wrapper = wrapper.child(
            div()
                .absolute()
                .left(px(10.))
                .right(px(10.))
                .bottom(px(0.))
                .h(px(1.))
                .bg(with_alpha(
                    t.border_hairline,
                    t.border_hairline.alpha * 0.55,
                )),
        );
    }

    wrapper
}
