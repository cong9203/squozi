//! Integrated Card Top Bars:
//! - Card 1 (`1B` + `3B`): 2-tier divider-free header (`36px` Tier 1 brand/file-info + `38px`
//!   Tier 2 action bar).
//! - Card 2 (`2A` + `4A`): titleless `38px` caption bar with left-aligned `[Settings]` and
//!   right-aligned `[Min] [Max/Restore] [Close]`.
//!
//! Uses `gpui-ce`'s built-in `WindowControlArea::{Drag, Min, Max, Close}` so window dragging,
//! Aero Snap, double-click maximize/restore, Windows 11 Snap Layouts on Maximize hover, and
//! native caption button clicks work with zero `unsafe` Win32 subclassing.
//!
//! Note: Caption buttons (`Min`, `Max`, `Close`) intentionally do NOT attach `.on_click(...)`
//! because `gpui_ce_windows` executes `SW_MINIMIZE`, `SW_MAXIMIZE`/`SW_NORMAL`, and `WM_CLOSE`
//! natively in `handle_nc_mouse_up_msg` whenever GPUI does not consume the non-client mouse-up.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, BoxShadow, Div, FocusHandle, FontWeight, ObjectFit, RenderImage, Rgba, Window,
    WindowControlArea, div, img, prelude::*, px,
};
use squozi_core::QueueViewMode;

use crate::images::TITLEBAR_LOGO_LOGICAL_PX;
use crate::ui::UiCallback;
use crate::ui::icons::{Icon, icon};
use crate::ui::primitives::{ButtonKind, FOCUS_RING_PX, button, disabled_button, hairline};
use crate::ui::theme::{
    CARD_SMOOTHING, FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_CONTROL, RADIUS_CARD,
    TEXT_BODY, TEXT_CONTROL, Theme, tabular_nums, transparent,
};

pub const CARD1_TIER1_HEIGHT: f32 = 40.0;
pub const CARD1_TIER2_HEIGHT: f32 = 38.0;
pub const CARD2_TOP_BAR_HEIGHT: f32 = 40.0;
/// Top/left/bottom inset of Card 2's `28px` Settings button inside the `40px` bar so its
/// corner radius (`RADIUS_CARD - SETTINGS_BTN_INSET = 6px`) is strictly concentric with Card 2.
const SETTINGS_BTN_INSET: f32 = 6.0;

pub struct Card1TopBarProps<'a> {
    pub theme: &'a Theme,
    pub card1_width: f32,
    pub queue_visible: bool,
    pub queue_count: usize,
    pub queue_view_mode: QueueViewMode,
    pub batch_running: bool,
    pub active_filename: &'a str,
    pub active_size_summary: &'a str,
    pub app_logo: Option<&'a Arc<RenderImage>>,
    pub sidebar_focus: &'a FocusHandle,
    pub card_mode_focus: &'a FocusHandle,
    pub compact_mode_focus: &'a FocusHandle,
    pub clear_focus: &'a FocusHandle,
    pub add_files_focus: &'a FocusHandle,
    pub add_folder_focus: &'a FocusHandle,
    pub on_toggle_sidebar: UiCallback,
    pub on_set_view_mode: UiCallback<QueueViewMode>,
    pub on_clear_or_restore: UiCallback,
    pub on_add_files: UiCallback,
    pub on_add_folder: UiCallback,
}

pub struct Card2TopBarProps<'a> {
    pub theme: &'a Theme,
    pub update_available: bool,
    pub settings_focus: &'a FocusHandle,
    pub on_settings: UiCallback,
}

fn render_logo_mark(t: &Theme, app_logo: Option<&Arc<RenderImage>>) -> AnyElement {
    let logo_shadow =
        vec![BoxShadow::new(px(0.), px(2.), Rgba::new(0.0, 0.0, 0.0, 0.22)).blur_radius(px(6.))];
    match app_logo {
        Some(logo) => div()
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .size(px(TITLEBAR_LOGO_LOGICAL_PX))
            .rounded(px(6.))
            .shadow(logo_shadow)
            .child(
                img(logo.clone())
                    .size(px(TITLEBAR_LOGO_LOGICAL_PX))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element(),
        None => div()
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .size(px(TITLEBAR_LOGO_LOGICAL_PX))
            .rounded(px(6.))
            .bg(t.cta_fill)
            .shadow(logo_shadow)
            .child(
                div()
                    .size(px(12.))
                    .rounded(px(3.))
                    .border(px(1.5))
                    .border_color(t.on_accent),
            )
            .into_any_element(),
    }
}

fn render_queue_actions(
    t: &Theme,
    queue_count: usize,
    view_mode: QueueViewMode,
    batch_running: bool,
    focus: (&FocusHandle, &FocusHandle, &FocusHandle),
    on_set_view_mode: UiCallback<QueueViewMode>,
    on_clear_or_restore: UiCallback,
) -> Div {
    let (card_mode_focus, compact_mode_focus, clear_focus) = focus;
    let on_mode = Rc::new(on_set_view_mode);
    let on_mode_compact = on_mode.clone();
    let accent = t.accent_core;
    let hover = t.surface_hover;
    let is_card = view_mode == QueueViewMode::Card;

    let view_switcher = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .h(px(26.))
        .flex_none()
        .rounded(px(7.))
        .bg(t.surface_subtle)
        .border_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .id("q-mode-card")
                .track_focus(card_mode_focus)
                .flex()
                .items_center()
                .justify_center()
                .w(px(24.))
                .h(px(20.))
                .rounded(px(5.))
                .border(px(FOCUS_RING_PX))
                .border_color(if is_card {
                    t.border_hairline
                } else {
                    transparent()
                })
                .bg(if is_card {
                    t.surface_control
                } else {
                    transparent()
                })
                .text_color(if is_card {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .cursor_pointer()
                .hover(move |s| if is_card { s } else { s.bg(hover) })
                .focus_visible(move |s| s.border_color(accent))
                .on_click(move |_, window, cx| {
                    on_mode(&QueueViewMode::Card, window, cx);
                })
                .child(icon(
                    Icon::SquaresFour,
                    14.0,
                    if is_card {
                        t.text_primary
                    } else {
                        t.text_secondary
                    },
                )),
        )
        .child(
            div()
                .id("q-mode-compact")
                .track_focus(compact_mode_focus)
                .flex()
                .items_center()
                .justify_center()
                .w(px(24.))
                .h(px(20.))
                .rounded(px(5.))
                .border(px(FOCUS_RING_PX))
                .border_color(if !is_card {
                    t.border_hairline
                } else {
                    transparent()
                })
                .bg(if !is_card {
                    t.surface_control
                } else {
                    transparent()
                })
                .text_color(if !is_card {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .cursor_pointer()
                .hover(move |s| if !is_card { s } else { s.bg(hover) })
                .focus_visible(move |s| s.border_color(accent))
                .on_click(move |_, window, cx| {
                    on_mode_compact(&QueueViewMode::Compact, window, cx);
                })
                .child(icon(
                    Icon::List,
                    14.0,
                    if !is_card {
                        t.text_primary
                    } else {
                        t.text_secondary
                    },
                )),
        );

    let clear_btn = if queue_count == 0 || batch_running {
        disabled_button(t, "q-clear", Some(Icon::Trash), None, false)
            .w(px(26.))
            .h(px(26.))
            .px(px(0.))
    } else {
        button(
            t,
            "q-clear",
            ButtonKind::Ghost,
            Some(Icon::Trash),
            None,
            Some(clear_focus),
        )
        .w(px(26.))
        .h(px(26.))
        .px(px(0.))
        .on_click(move |_, window, cx| on_clear_or_restore(&(), window, cx))
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .flex_none()
        .child(view_switcher)
        .child(clear_btn)
}

fn render_add_buttons(
    t: &Theme,
    compact_labels: bool,
    batch_running: bool,
    add_files_focus: &FocusHandle,
    add_folder_focus: &FocusHandle,
    on_add_files: UiCallback,
    on_add_folder: UiCallback,
) -> Div {
    let files_label = if compact_labels {
        "+ Files"
    } else {
        "+ Add Files"
    };
    let folder_label = if compact_labels {
        "+ Folder"
    } else {
        "+ Add Folder"
    };
    if batch_running {
        return div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .flex_none()
            .child(disabled_button(
                t,
                "tb-add-files",
                Some(Icon::FilePlus),
                Some(files_label.into()),
                false,
            ))
            .child(disabled_button(
                t,
                "tb-add-folder",
                Some(Icon::FolderPlus),
                Some(folder_label.into()),
                false,
            ));
    }
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .flex_none()
        .child(
            button(
                t,
                "tb-add-files",
                ButtonKind::Glass,
                Some(Icon::FilePlus),
                Some(files_label.into()),
                Some(add_files_focus),
            )
            .h(px(28.))
            .px(px(8.))
            .on_click(move |_, window, cx| on_add_files(&(), window, cx)),
        )
        .child(
            button(
                t,
                "tb-add-folder",
                ButtonKind::Glass,
                Some(Icon::FolderPlus),
                Some(folder_label.into()),
                Some(add_folder_focus),
            )
            .h(px(28.))
            .px(px(8.))
            .on_click(move |_, window, cx| on_add_folder(&(), window, cx)),
        )
}

/// Renders Card 1's 2-tier header (`1B` + `3A` + `4A` drag regions) with a single `1px`
/// horizontal divider between Tier 1 and Tier 2.
///
/// - Tier 1 (`40px`, draggable): `[24x24 Shadowed Logo + Squozi - Image Compressor]` +
///   drag spacer + `[Filename & Size Delta]`.
/// - Tier 2 (`38px`): `[Card/Compact]` + `[Clear]` on left (hidden when Queue is collapsed),
///   drag spacer in middle, `[+ Add Files]` + `[+ Add Folder]` on right.
#[must_use]
pub fn render_card1_top_bar(props: Card1TopBarProps<'_>) -> Div {
    let t = props.theme;
    let logo = render_logo_mark(t, props.app_logo);
    let compact_add = props.card1_width < 540.0;
    let show_subtitle = props.card1_width >= 580.0;

    let brand = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .h_full()
        .flex_none()
        .window_control_area(WindowControlArea::Drag)
        .child(logo)
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(TEXT_BODY))
                .line_height(px(LINE_HEIGHT_BODY))
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child(if show_subtitle {
                    "Squozi - Image Compressor"
                } else {
                    "Squozi"
                }),
        );

    let mut tier1 = div()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(CARD1_TIER1_HEIGHT))
        .flex_none()
        .px(px(12.))
        .gap(px(8.))
        .bg(transparent())
        .child(brand)
        .child(
            div()
                .flex_1()
                .min_w(px(12.))
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        );

    if !props.active_filename.is_empty() {
        tier1 = tier1.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .min_w_0()
                .flex_shrink(1.0)
                .h_full()
                .gap(px(8.))
                .window_control_area(WindowControlArea::Drag)
                .child(
                    div()
                        .min_w_0()
                        .flex_shrink(1.0)
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(TEXT_BODY))
                        .line_height(px(LINE_HEIGHT_BODY))
                        .text_color(t.text_primary)
                        .text_ellipsis()
                        .child(props.active_filename.to_string()),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .line_height(px(LINE_HEIGHT_CONTROL))
                        .text_color(t.text_muted)
                        .whitespace_nowrap()
                        .child(props.active_size_summary.to_string()),
                ),
        );
    }

    let on_toggle_sidebar = props.on_toggle_sidebar;
    let sidebar_active = props.queue_visible;
    let sidebar_accent = t.accent_core;
    let sidebar_hover = t.surface_hover;
    let sidebar_btn = div()
        .id("tb-toggle-sidebar")
        .track_focus(props.sidebar_focus)
        .flex()
        .items_center()
        .justify_center()
        .size(px(26.))
        .flex_none()
        .rounded(px(6.))
        .border(px(FOCUS_RING_PX))
        .border_color(if sidebar_active {
            t.accent_border_tint
        } else {
            transparent()
        })
        .bg(if sidebar_active {
            t.accent_soft_tint
        } else {
            transparent()
        })
        .cursor_pointer()
        .hover(move |s| {
            if sidebar_active {
                s
            } else {
                s.bg(sidebar_hover)
            }
        })
        .focus_visible(move |s| s.border_color(sidebar_accent))
        .on_click(move |_, window, cx| on_toggle_sidebar(&(), window, cx))
        .child(icon(
            Icon::SidebarSimple,
            16.0,
            if sidebar_active {
                t.accent_core
            } else {
                t.text_secondary
            },
        ));

    let mut tier2_left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .flex_none()
        .child(sidebar_btn);

    if props.queue_visible {
        tier2_left = tier2_left.child(render_queue_actions(
            t,
            props.queue_count,
            props.queue_view_mode,
            props.batch_running,
            (
                props.card_mode_focus,
                props.compact_mode_focus,
                props.clear_focus,
            ),
            props.on_set_view_mode,
            props.on_clear_or_restore,
        ));
    }

    let tier2 = div()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(CARD1_TIER2_HEIGHT))
        .flex_none()
        .px(px(12.))
        .gap(px(8.))
        .bg(transparent())
        .child(tier2_left)
        .child(
            div()
                .flex_1()
                .min_w(px(12.))
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .child(render_add_buttons(
            t,
            compact_add,
            props.batch_running,
            props.add_files_focus,
            props.add_folder_focus,
            props.on_add_files,
            props.on_add_folder,
        ));

    div()
        .flex()
        .flex_col()
        .w_full()
        .flex_none()
        .bg(transparent())
        .child(tier1)
        .child(hairline(t))
        .child(tier2)
}

/// Renders Card 2's titleless `38px` divider-free top bar (`2A` + `4A`).
///
/// Left: `[Settings]` gear icon button.
/// Middle: `flex-1` draggable spacer.
/// Right: `[Min]` `[Max/Restore]` `[Close]`.
#[must_use]
pub fn render_card2_top_bar(props: Card2TopBarProps<'_>, window: &Window) -> Div {
    let t = props.theme;
    let is_maximized = window.is_maximized();
    let on_settings = props.on_settings;

    let hover = t.surface_hover;
    let pressed = t.surface_pressed;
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

    let caption_buttons = div()
        .flex()
        .flex_row()
        .items_center()
        .h_full()
        .flex_none()
        .child(
            div()
                .id("cap-min")
                .window_control_area(WindowControlArea::Min)
                .flex()
                .items_center()
                .justify_center()
                .w(px(40.))
                .h_full()
                .bg(transparent())
                .text_color(t.text_primary)
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .child(icon(Icon::Minus, 14.0, t.text_primary)),
        )
        .child(
            div()
                .id("cap-max")
                .window_control_area(WindowControlArea::Max)
                .flex()
                .items_center()
                .justify_center()
                .w(px(40.))
                .h_full()
                .bg(transparent())
                .text_color(t.text_primary)
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .child(icon(
                    if is_maximized {
                        Icon::Copy
                    } else {
                        Icon::Square
                    },
                    13.0,
                    t.text_primary,
                )),
        )
        .child(
            div()
                .id("cap-close")
                .group("cap-close")
                .window_control_area(WindowControlArea::Close)
                .flex()
                .items_center()
                .justify_center()
                .w(px(40.))
                .h_full()
                .rounded_tr(px(RADIUS_CARD))
                .rounded_smoothing(CARD_SMOOTHING)
                .bg(transparent())
                .text_color(t.text_primary)
                .hover(move |s| s.bg(close_hover).text_color(white))
                .active(move |s| s.bg(close_pressed).text_color(white))
                .child(
                    icon(Icon::Close, 14.0, t.text_primary)
                        .group_hover("cap-close", move |s| s.text_color(white)),
                ),
        );

    div()
        .flex()
        .flex_col()
        .w_full()
        .flex_none()
        .bg(transparent())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .h(px(CARD2_TOP_BAR_HEIGHT))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h_full()
                        .pl(px(SETTINGS_BTN_INSET))
                        .flex_none()
                        .child({
                            let mut settings_btn = button(
                                t,
                                "tb-settings",
                                ButtonKind::Glass,
                                Some(Icon::Gear),
                                None,
                                Some(props.settings_focus),
                            )
                            .relative()
                            .size(px(28.))
                            .px(px(0.))
                            .rounded(px(RADIUS_CARD - SETTINGS_BTN_INSET))
                            .rounded_smoothing(CARD_SMOOTHING)
                            .on_click(move |_, window, cx| on_settings(&(), window, cx));
                            if props.update_available {
                                settings_btn = settings_btn.child(
                                    div()
                                        .absolute()
                                        .top(px(3.))
                                        .right(px(3.))
                                        .size(px(6.))
                                        .rounded_full()
                                        .bg(t.accent_core),
                                );
                            }
                            settings_btn
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag),
                )
                .child(caption_buttons),
        )
        .child(hairline(t))
}
