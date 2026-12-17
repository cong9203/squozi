//! Virtualized 300-item frameless Queue Pane (Card View `58px` & Compact List View `35px`)
//! sitting directly on Card 1's glass surface with subtle inset item dividers and a flat
//! bottom footer (`2B`) housing the `ButtonKind::Glass` `Output` button.

use gpui::{
    Div, FocusHandle, FontWeight, ObjectFit, UniformListScrollHandle, div, img, prelude::*, px,
    uniform_list,
};
use squozi_core::QueueViewMode;

use crate::mock_data::MockQueueRow;
use crate::ui::UiCallback;
use crate::ui::icons::Icon;
use crate::ui::primitives::{ButtonKind, badge, button};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_MICRO, RADIUS_BADGE, RADIUS_CONTROL,
    RADIUS_ITEM, TEXT_BODY, TEXT_CONTROL, TEXT_MICRO, TEXT_SECTION, Theme, tabular_nums,
    transparent, with_alpha,
};

const QUEUE_FOOTER_HEIGHT: f32 = 40.0;
const CARD_ROW_HEIGHT: f32 = 60.0;
const COMPACT_ROW_HEIGHT: f32 = 36.0;

pub struct QueuePaneProps<'a> {
    pub theme: &'a Theme,
    pub items: &'a [MockQueueRow],
    pub selected_index: usize,
    pub view_mode: QueueViewMode,
    pub scroll_handle: &'a UniformListScrollHandle,
    pub output_folder_focus: &'a FocusHandle,
    pub on_select_item: UiCallback<usize>,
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
                    .child("Queue cleared"),
            )
            .child(
                div()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_CONTROL))
                    .text_color(t.text_muted)
                    .text_center()
                    .child("Click Restore in the header to reload 300 mock items"),
            )
            .into_any_element()
    } else {
        let rows: Vec<MockQueueRow> = props.items.to_vec();
        let theme = t.clone();
        let selected_index = props.selected_index;
        let view_mode = props.view_mode;
        let on_select = std::rc::Rc::new(props.on_select_item);
        uniform_list(
            "queue-uniform-list",
            total_count,
            move |range, _window, _cx| {
                range
                    .filter_map(|idx| rows.get(idx).map(|row| (idx, row)))
                    .map(|(idx, row)| {
                        render_queue_row(
                            &theme,
                            idx,
                            row,
                            idx == selected_index,
                            idx + 1 < total_count,
                            view_mode,
                            on_select.clone(),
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
        .child(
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
            .on_click(move |_, window, cx| on_open_output_folder(&(), window, cx)),
        );

    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(transparent())
        .child(body)
        .child(footer)
}

fn render_queue_row(
    t: &Theme,
    idx: usize,
    row: &MockQueueRow,
    selected: bool,
    show_divider: bool,
    mode: QueueViewMode,
    on_select: std::rc::Rc<UiCallback<usize>>,
) -> Div {
    let is_card = mode == QueueViewMode::Card;
    let outer_h = if is_card {
        CARD_ROW_HEIGHT
    } else {
        COMPACT_ROW_HEIGHT
    };
    let row_hover = t.queue_row_hover;

    let delta_fg = if row.is_optimized {
        t.status_optimized
    } else {
        t.status_saved
    };
    let delta_bg = if row.is_optimized {
        t.status_optimized_pill
    } else {
        t.status_saved_pill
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
        .border_color(t.border_hairline);
    if let Some(thumb) = &row.thumbnail {
        thumb_box = thumb_box.child(img(thumb.clone()).size_full().object_fit(ObjectFit::Cover));
    }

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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_BODY))
                    .line_height(px(LINE_HEIGHT_BODY))
                    .text_color(t.text_primary)
                    .text_ellipsis()
                    .child(row.filename.clone()),
            );
        if !row.conversion_badge.is_empty() {
            top_line = top_line.child(badge(
                t,
                row.conversion_badge.clone(),
                t.text_secondary,
                t.surface_subtle,
                true,
                false,
            ));
        }

        let bottom_line = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_NUM)
                    .font_features(tabular_nums())
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_MICRO))
                    .line_height(px(LINE_HEIGHT_MICRO))
                    .text_color(t.text_secondary)
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(row.size_summary.clone()),
            )
            .child(badge(
                t,
                row.delta_label.clone(),
                delta_fg,
                delta_bg,
                false,
                !row.is_optimized,
            ));

        inner = inner.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(2.))
                .child(top_line)
                .child(bottom_line),
        );
    } else {
        inner = inner
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(TEXT_BODY))
                    .line_height(px(LINE_HEIGHT_BODY))
                    .text_color(t.text_primary)
                    .text_ellipsis()
                    .child(row.filename.clone()),
            )
            .child(badge(
                t,
                row.delta_label.clone(),
                delta_fg,
                delta_bg,
                false,
                !row.is_optimized,
            ));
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
