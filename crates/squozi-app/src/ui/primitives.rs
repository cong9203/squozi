//! Zero-Fluent Squozi controls (style-only builders).
//!
//! Builders return a styled element; the owning view attaches `on_click` / drag handlers with
//! `cx.listener(..)`. Keyboard focus is a crisp `1.5px` `accent-core` border (`focus_visible`),
//! never a blurred glow, and every control reserves that `1.5px` border to avoid layout shift.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, BoxShadow, Div, ElementId, FocusHandle, FontWeight, MouseButton, Pixels, Rgba,
    SharedString, Stateful, canvas, div, prelude::*, px,
};

use crate::ui::icons::{Icon, icon};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, RADIUS_BADGE, RADIUS_CONTROL, TEXT_BODY, TEXT_CONTROL, TEXT_MICRO, Theme,
    tabular_nums, transparent,
};

/// Width of the reserved (often transparent) control border / focus ring.
pub const FOCUS_RING_PX: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    #[allow(dead_code)]
    Secondary,
    Glass,
    Ghost,
    Primary,
}

/// Standard `28px` button with optional icon + label.
#[must_use]
pub fn button(
    t: &Theme,
    id: impl Into<ElementId>,
    kind: ButtonKind,
    glyph: Option<Icon>,
    label: Option<SharedString>,
    focus: Option<&FocusHandle>,
) -> Stateful<Div> {
    let (bg, hover_bg, pressed_bg, fg, border) = match kind {
        ButtonKind::Secondary => (
            t.surface_control,
            t.surface_subtle,
            t.surface_pressed,
            t.text_primary,
            t.border_control,
        ),
        ButtonKind::Glass => (
            t.glass_btn_bg,
            t.glass_btn_hover,
            t.glass_btn_pressed,
            t.text_primary,
            t.glass_btn_border,
        ),
        ButtonKind::Ghost => (
            transparent(),
            t.surface_hover,
            t.surface_pressed,
            t.text_secondary,
            transparent(),
        ),
        ButtonKind::Primary => (
            t.cta_fill,
            t.cta_fill,
            t.surface_pressed,
            t.on_accent,
            transparent(),
        ),
    };
    let accent = t.accent_core;
    let primary = kind == ButtonKind::Primary;
    let ghost_like = kind == ButtonKind::Ghost;
    let is_glass = kind == ButtonKind::Glass;

    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .h(px(28.))
        .px(px(7.5))
        .flex_none()
        .rounded(px(RADIUS_CONTROL))
        .border(px(if is_glass { 1.0 } else { FOCUS_RING_PX }))
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .font_family(FONT_UI)
        .text_size(px(if primary { TEXT_BODY } else { TEXT_CONTROL }))
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| {
            if primary {
                s.opacity(0.92)
            } else if ghost_like {
                s.bg(hover_bg)
                    .text_color(Rgba::new(fg.red, fg.green, fg.blue, 1.0))
            } else {
                s.bg(hover_bg)
            }
        })
        .active(move |s| s.bg(pressed_bg))
        .focus_visible(move |s| s.border_color(accent));
    if is_glass {
        el = el.shadow(vec![
            BoxShadow::new(px(0.), px(1.), t.glass_btn_shadow).blur_radius(px(4.)),
        ]);
    }
    if let Some(handle) = focus {
        el = el.track_focus(handle);
    }
    if let Some(g) = glyph {
        el = el.child(icon(g, 16.0, fg));
    }
    if let Some(l) = label {
        el = el.child(l);
    }
    el
}

/// Container track for a segmented control (`Light | Dark | System`, `Card | Compact`...).
#[must_use]
pub fn segmented_track(t: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .w_full()
        .rounded(px(RADIUS_CONTROL))
        .bg(t.surface_subtle)
        .border_1()
        .border_color(t.border_hairline)
}

/// One option of a segmented control (equal-width).
#[must_use]
pub fn segment_option(
    t: &Theme,
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    focus: Option<&FocusHandle>,
) -> Stateful<Div> {
    let accent = t.accent_core;
    let hover = t.surface_hover;
    let mut el = div()
        .id(id)
        .flex_1()
        .h(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border(px(FOCUS_RING_PX))
        .border_color(if selected {
            t.border_hairline
        } else {
            transparent()
        })
        .bg(if selected {
            t.surface_control
        } else {
            transparent()
        })
        .font_family(FONT_UI)
        .text_size(px(TEXT_CONTROL))
        .font_weight(if selected {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(if selected {
            t.text_primary
        } else {
            t.text_secondary
        })
        .whitespace_nowrap()
        .cursor_pointer()
        .focus_visible(move |s| s.border_color(accent))
        .child(label);
    if !selected {
        el = el.hover(move |s| s.bg(hover));
    }
    if let Some(handle) = focus {
        el = el.track_focus(handle);
    }
    el
}

/// `36x20` switch.
#[must_use]
pub fn toggle_switch(
    t: &Theme,
    id: impl Into<ElementId>,
    checked: bool,
    focus: Option<&FocusHandle>,
) -> Stateful<Div> {
    let accent = t.accent_core;
    let mut el = div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(40.))
        .h(px(24.))
        .rounded_full()
        .border(px(FOCUS_RING_PX))
        .border_color(transparent())
        .cursor_pointer()
        .focus_visible(move |s| s.border_color(accent))
        .child(
            div()
                .absolute()
                .left(px(1.))
                .top(px(3.))
                .w(px(36.))
                .h(px(18.))
                .rounded_full()
                .bg(if checked {
                    t.accent_core
                } else {
                    t.border_control
                }),
        )
        .child(
            div()
                .absolute()
                .top(px(5.))
                .left(px(if checked { 20.0 } else { 3.0 }))
                .size(px(14.))
                .rounded_full()
                .bg(Rgba::new(1.0, 1.0, 1.0, 1.0)),
        );
    if let Some(handle) = focus {
        el = el.track_focus(handle);
    }
    el
}

/// Circular accent swatch (`22px` dot inside a `1.5px` selection ring).
#[allow(dead_code)]
#[must_use]
pub fn accent_swatch(
    t: &Theme,
    id: impl Into<ElementId>,
    swatch: Rgba,
    selected: bool,
    focus: Option<&FocusHandle>,
) -> Stateful<Div> {
    let accent = t.accent_core;
    let hover = t.border_control;
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .size(px(30.))
        .rounded_full()
        .border(px(FOCUS_RING_PX))
        .border_color(if selected {
            t.text_primary
        } else {
            transparent()
        })
        .cursor_pointer()
        .hover(move |s| s.border_color(hover))
        .focus_visible(move |s| s.border_color(accent))
        .child(div().size(px(22.)).rounded_full().bg(swatch));
    if let Some(handle) = focus {
        el = el.track_focus(handle);
    }
    el
}

/// `1px` hairline horizontal divider.
#[must_use]
pub fn hairline(t: &Theme) -> Div {
    div().w_full().h(px(1.)).flex_none().bg(t.border_hairline)
}

/// Compact `11px` Medium badge (`FONT_UI` for text/format/status, `FONT_NUM` + `tnum` for numeric deltas).
#[must_use]
pub fn badge(
    t: &Theme,
    text: impl Into<SharedString>,
    fg: Rgba,
    bg: Rgba,
    bordered: bool,
    numeric: bool,
) -> Div {
    let mut el = div()
        .flex()
        .items_center()
        .flex_none()
        .h(px(18.))
        .px(px(5.))
        .rounded(px(RADIUS_BADGE))
        .bg(bg)
        .text_color(fg)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_MICRO))
        .whitespace_nowrap()
        .child(text.into());
    el = if numeric {
        el.font_family(FONT_NUM).font_features(tabular_nums())
    } else {
        el.font_family(FONT_UI)
    };
    if bordered {
        el = el.border_1().border_color(t.border_hairline);
    }
    el
}

/// Disabled-state button matching `button` geometry with zero hover/active interaction.
#[must_use]
pub fn disabled_button(
    t: &Theme,
    id: impl Into<ElementId>,
    glyph: Option<Icon>,
    label: Option<SharedString>,
    primary_size: bool,
) -> Stateful<Div> {
    let fg = t.text_muted;
    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .h(px(if primary_size { 38.0 } else { 28.0 }))
        .px(px(8.))
        .flex_none()
        .rounded(px(RADIUS_CONTROL))
        .border(px(FOCUS_RING_PX))
        .border_color(t.border_hairline)
        .bg(t.surface_subtle)
        .text_color(fg)
        .font_family(FONT_UI)
        .text_size(px(if primary_size {
            TEXT_BODY
        } else {
            TEXT_CONTROL
        }))
        .font_weight(if primary_size {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .cursor_default();
    if let Some(g) = glyph {
        el = el.child(icon(g, 16.0, fg));
    }
    if let Some(l) = label {
        el = el.child(l);
    }
    el
}

/// Pure `gpui-ce` interactive `1..=100` slider with `tnum` readout and bounds capture for drag.
#[must_use]
pub fn quality_slider(
    t: &Theme,
    id: impl Into<ElementId>,
    label: &'static str,
    value: u8,
    bounds_cell: Rc<Cell<Bounds<Pixels>>>,
    on_pointer_down: impl Fn(f32, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    let clamped = value.clamp(1, 100);
    let pct = f32::from(clamped - 1) / 99.0;
    let bounds_capture = bounds_cell.clone();

    let track = div()
        .id(id)
        .relative()
        .w_full()
        .h(px(22.))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let b = bounds_cell.get();
            let w = f32::from(b.size.width);
            if w > 1.0 {
                let ratio =
                    ((f32::from(event.position.x) - f32::from(b.origin.x)) / w).clamp(0.0, 1.0);
                on_pointer_down(ratio, window, cx);
            }
            cx.stop_propagation();
        })
        .child(
            canvas(
                move |bounds, _, _| bounds_capture.set(bounds),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        // Background track
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(t.border_control)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(pct))
                        .rounded_full()
                        .bg(t.accent_core),
                ),
        )
        // Circular thumb
        .child(
            div()
                .absolute()
                .left(gpui::relative(pct))
                .ml(px(-7.))
                .top(px(4.))
                .size(px(14.))
                .rounded_full()
                .bg(t.surface_opaque)
                .border_2()
                .border_color(t.accent_core)
                .shadow(vec![
                    BoxShadow::new(px(0.), px(1.), Rgba::new(0.0, 0.0, 0.0, 0.20))
                        .blur_radius(px(4.)),
                ]),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .w_full()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_secondary)
                        .child(label),
                )
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_primary)
                        .child(format!("{clamped}")),
                ),
        )
        .child(track)
}

/// Compact single-line editable text field (`28px` height, `1.5px` `accent_core` active border).
#[must_use]
pub fn inline_text_field(
    t: &Theme,
    id: impl Into<ElementId>,
    value: &str,
    placeholder: &'static str,
    active: bool,
    numeric_font: bool,
) -> Stateful<Div> {
    let empty = value.is_empty();
    let display = if empty {
        placeholder.to_string()
    } else {
        value.to_string()
    };

    let mut text_el = div()
        .flex_1()
        .min_w_0()
        .font_weight(FontWeight::NORMAL)
        .text_size(px(TEXT_CONTROL))
        .text_color(if empty { t.text_muted } else { t.text_primary })
        .whitespace_nowrap()
        .text_ellipsis()
        .child(display);

    text_el = if numeric_font {
        text_el.font_family(FONT_NUM).font_features(tabular_nums())
    } else {
        text_el.font_family(FONT_UI)
    };

    let mut box_el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(28.))
        .px(px(8.))
        .gap(px(2.))
        .rounded(px(RADIUS_CONTROL))
        .bg(t.surface_control)
        .border(px(FOCUS_RING_PX))
        .border_color(if active {
            t.accent_core
        } else {
            t.border_control
        })
        .cursor_text()
        .child(text_el);

    if active {
        box_el = box_el.child(
            div()
                .flex_none()
                .w(px(1.5))
                .h(px(14.))
                .rounded_full()
                .bg(t.accent_core),
        );
    }

    box_el
}
