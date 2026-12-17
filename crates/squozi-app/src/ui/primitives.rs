//! Zero-Fluent Squozi controls (style-only builders).
//!
//! Builders return a styled element; the owning view attaches `on_click` / drag handlers with
//! `cx.listener(..)`. Keyboard focus is a crisp `1.5px` `accent-core` border (`focus_visible`),
//! never a blurred glow, and every control reserves that `1.5px` border to avoid layout shift.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Bounds, BoxShadow, Div, ElementId, FocusHandle, FontWeight,
    MouseButton, Pixels, Rgba, SharedString, Stateful, Window, canvas, div, ease_out_quint,
    prelude::*, px,
};

use crate::ui::icons::{Icon, icon};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_CONTROL, LINE_HEIGHT_MICRO, RADIUS_BADGE,
    RADIUS_CONTROL, TEXT_BODY, TEXT_CONTROL, TEXT_MICRO, Theme, tabular_nums, transparent,
    with_alpha,
};

/// Width of the reserved (often transparent) control border / focus ring.
pub const FOCUS_RING_PX: f32 = 1.5;

/// Tracks previous/current index and monotonic generation for restartable GPUI animations.
///
/// When `generation == 0` (initial mount), controls render statically at `curr` with zero animation.
/// Every user transition increments `generation`, changing the `(control_key, generation)`
/// `ElementId` passed to `with_animation` so each subsequent click smoothly animates `prev -> curr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ControlAnimState {
    pub prev: usize,
    pub curr: usize,
    pub generation: u64,
}

impl ControlAnimState {
    #[must_use]
    pub const fn static_at(index: usize) -> Self {
        Self {
            prev: index,
            curr: index,
            generation: 0,
        }
    }

    pub fn transition(&mut self, from: usize, to: usize) {
        if from != to {
            self.prev = from;
            self.curr = to;
            self.generation = self.generation.wrapping_add(1).max(1);
        }
    }
}

/// Click callback for an option inside [`raised_segmented_control`].
pub type SegmentClickCallback = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// One option in [`raised_segmented_control`].
pub struct SegmentOptionItem {
    pub id: &'static str,
    pub label: &'static str,
    pub selected: bool,
    pub on_click: SegmentClickCallback,
}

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
            t.cta_hover_top,
            t.cta_pressed,
            t.on_accent,
            t.cta_border,
        ),
    };
    let accent = t.accent_core;
    let primary = kind == ButtonKind::Primary;
    let ghost_like = kind == ButtonKind::Ghost;
    let is_glass = kind == ButtonKind::Glass;
    let primary_hover_bg = t.cta_hover_bg();

    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .h(px(28.))
        .px(px(8.))
        .flex_none()
        .rounded(px(RADIUS_CONTROL))
        .border(px(if is_glass || primary {
            1.0
        } else {
            FOCUS_RING_PX
        }))
        .border_color(border)
        .text_color(fg)
        .font_family(FONT_UI)
        .text_size(px(if primary { TEXT_BODY } else { TEXT_CONTROL }))
        .line_height(px(if primary {
            LINE_HEIGHT_BODY
        } else {
            LINE_HEIGHT_CONTROL
        }))
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| {
            if primary {
                s.bg(primary_hover_bg)
            } else if ghost_like {
                s.bg(hover_bg)
                    .text_color(Rgba::new(fg.red, fg.green, fg.blue, 1.0))
            } else {
                s.bg(hover_bg)
            }
        })
        .active(move |s| s.bg(pressed_bg))
        .focus_visible(move |s| s.border_color(accent));
    if primary {
        el = el.bg(t.cta_glass_bg()).shadow(vec![
            BoxShadow::new(px(0.), px(1.), t.cta_specular)
                .blur_radius(px(1.5))
                .inset(),
            BoxShadow::new(px(0.), px(2.), t.cta_shadow).blur_radius(px(8.)),
        ]);
    } else {
        el = el.bg(bg);
    }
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

/// Raised-glass segmented control with a smooth sliding active-pill animation (~165ms ease-out).
#[must_use]
pub fn raised_segmented_control(
    t: &Theme,
    anim_key: &'static str,
    anim: ControlAnimState,
    options: Vec<SegmentOptionItem>,
) -> Div {
    let count = options.len().max(1);
    let count_f = count as f32;
    let selected_idx = options
        .iter()
        .position(|opt| opt.selected)
        .unwrap_or(0)
        .min(count - 1);

    let pill_base = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(gpui::relative(1.0 / count_f))
        .rounded(px(6.))
        .bg(t.seg_pill_bg())
        .border_1()
        .border_color(t.seg_pill_border)
        .shadow(vec![
            BoxShadow::new(px(0.), px(1.), t.seg_pill_specular)
                .blur_radius(px(1.))
                .inset(),
            BoxShadow::new(px(0.), px(1.), t.seg_pill_shadow).blur_radius(px(4.)),
        ]);

    let pill_layer = if anim.generation > 0 && anim.prev != anim.curr && anim.curr == selected_idx {
        let from_idx = anim.prev.min(count - 1) as f32;
        let to_idx = selected_idx as f32;
        div()
            .absolute()
            .inset(px(2.))
            .child(pill_base.with_animation(
                (anim_key, anim.generation),
                Animation::new(Duration::from_millis(165)).with_easing(ease_out_quint()),
                move |el, delta| {
                    let pos = from_idx + (to_idx - from_idx) * delta;
                    el.left(gpui::relative(pos / count_f))
                },
            ))
    } else {
        div()
            .absolute()
            .inset(px(2.))
            .child(pill_base.left(gpui::relative(selected_idx as f32 / count_f)))
    };

    let accent = t.accent_core;
    let hover = t.surface_hover;
    let mut row = div().relative().flex().flex_row().items_center().w_full();

    for opt in options {
        let on_click = opt.on_click;
        let selected = opt.selected;
        let mut cell = div()
            .id(opt.id)
            .flex_1()
            .h(px(26.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .border(px(FOCUS_RING_PX))
            .border_color(transparent())
            .bg(transparent())
            .font_family(FONT_UI)
            .text_size(px(TEXT_CONTROL))
            .line_height(px(LINE_HEIGHT_CONTROL))
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if selected {
                t.text_primary
            } else {
                t.text_secondary
            })
            .whitespace_nowrap()
            .cursor_pointer()
            .focus_visible(move |s| s.border_color(accent))
            .on_click(move |_, w, cx| on_click(w, cx))
            .child(opt.label);
        if !selected {
            cell = cell.hover(move |s| s.bg(hover));
        }
        row = row.child(cell);
    }

    div()
        .relative()
        .w_full()
        .p(px(2.))
        .rounded(px(RADIUS_CONTROL))
        .bg(t.seg_track_bg)
        .border_1()
        .border_color(t.border_hairline)
        .child(pill_layer)
        .child(row)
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
        .line_height(px(LINE_HEIGHT_CONTROL))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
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

/// macOS-inspired full-pill toggle switch (`38x20` track, elongated `20x16` white capsule thumb)
/// with smooth horizontal slide animation when `anim.gen > 0`.
#[must_use]
pub fn toggle_switch_animated(
    t: &Theme,
    id: &'static str,
    checked: bool,
    anim: ControlAnimState,
    focus: Option<&FocusHandle>,
) -> Stateful<Div> {
    let accent = t.accent_core;
    let target_idx = usize::from(checked);
    let thumb_left_off = 2.0_f32;
    let thumb_left_on = 16.0_f32;
    let target_x = if checked {
        thumb_left_on
    } else {
        thumb_left_off
    };

    let thumb_base = div()
        .absolute()
        .top(px(2.))
        .w(px(20.))
        .h(px(16.))
        .rounded_full()
        .bg(Rgba::new(1.0, 1.0, 1.0, 1.0))
        .shadow(vec![
            BoxShadow::new(px(0.), px(1.), Rgba::new(0.0, 0.0, 0.0, 0.24)).blur_radius(px(3.)),
        ]);

    let track = div()
        .relative()
        .w(px(38.))
        .h(px(20.))
        .rounded_full()
        .bg(if checked {
            t.accent_core
        } else {
            t.toggle_off_track
        })
        .shadow(vec![
            BoxShadow::new(
                px(0.),
                px(1.),
                if checked {
                    Rgba::new(0.0, 0.0, 0.0, 0.14)
                } else {
                    Rgba::new(0.0, 0.0, 0.0, 0.10)
                },
            )
            .blur_radius(px(2.))
            .inset(),
        ]);

    let track = if anim.generation > 0 && anim.prev != anim.curr && anim.curr == target_idx {
        let from_x = if anim.prev == 1 {
            thumb_left_on
        } else {
            thumb_left_off
        };
        let to_x = target_x;
        track.child(thumb_base.with_animation(
            (id, anim.generation),
            Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
            move |el, delta| el.left(px(from_x + (to_x - from_x) * delta)),
        ))
    } else {
        track.child(thumb_base.left(px(target_x)))
    };

    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(42.))
        .h(px(24.))
        .rounded_full()
        .border(px(FOCUS_RING_PX))
        .border_color(transparent())
        .cursor_pointer()
        .focus_visible(move |s| s.border_color(accent))
        .child(track);
    if let Some(handle) = focus {
        el = el.track_focus(handle);
    }
    el
}

/// Static wrapper around [`toggle_switch_animated`] for views without transition tracking.
#[must_use]
pub fn toggle_switch(
    t: &Theme,
    id: &'static str,
    checked: bool,
    focus: Option<&FocusHandle>,
) -> Stateful<Div> {
    toggle_switch_animated(
        t,
        id,
        checked,
        ControlAnimState::static_at(usize::from(checked)),
        focus,
    )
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
        .line_height(px(LINE_HEIGHT_MICRO))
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
        .line_height(px(if primary_size {
            LINE_HEIGHT_BODY
        } else {
            LINE_HEIGHT_CONTROL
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

/// Pure `gpui-ce` macOS-inspired `1..=100` slider with accent fill, white rounded-pill thumb,
/// hover/drag lift response, `tnum` readout, and bounds capture for drag.
#[must_use]
pub fn quality_slider(
    t: &Theme,
    id: &'static str,
    label: &'static str,
    value: u8,
    is_dragging: bool,
    bounds_cell: Rc<Cell<Bounds<Pixels>>>,
    on_pointer_down: impl Fn(f32, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    let clamped = value.clamp(1, 100);
    let pct = f32::from(clamped - 1) / 99.0;
    let bounds_capture = bounds_cell.clone();
    let accent = t.accent_core;
    let thumb_w = 22.0_f32;
    let thumb_h = if is_dragging { 16.0_f32 } else { 14.0_f32 };
    let thumb_top = (22.0 - thumb_h) * 0.5;
    let rest_border = Rgba::new(0.0, 0.0, 0.0, 0.14);
    let hover_shadow = vec![
        BoxShadow::new(px(0.), px(0.), with_alpha(accent, 0.30))
            .blur_radius(px(4.))
            .spread_radius(px(1.5)),
        BoxShadow::new(px(0.), px(2.), Rgba::new(0.0, 0.0, 0.0, 0.24)).blur_radius(px(5.)),
    ];
    let active_shadow = vec![
        BoxShadow::new(px(0.), px(0.), with_alpha(accent, 0.44))
            .blur_radius(px(5.))
            .spread_radius(px(2.)),
        BoxShadow::new(px(0.), px(2.), Rgba::new(0.0, 0.0, 0.0, 0.28)).blur_radius(px(6.)),
    ];
    let rest_shadow =
        vec![BoxShadow::new(px(0.), px(1.), Rgba::new(0.0, 0.0, 0.0, 0.22)).blur_radius(px(4.))];

    let mut thumb = div()
        .absolute()
        .left(gpui::relative(pct))
        .ml(px(-thumb_w * pct))
        .top(px(thumb_top))
        .w(px(thumb_w))
        .h(px(thumb_h))
        .rounded_full()
        .bg(Rgba::new(1.0, 1.0, 1.0, 1.0))
        .border(px(if is_dragging { 1.5 } else { 1.0 }))
        .border_color(if is_dragging { accent } else { rest_border })
        .shadow(if is_dragging {
            active_shadow
        } else {
            rest_shadow
        });
    if !is_dragging {
        thumb = thumb.group_hover(id, move |s| s.border_color(accent).shadow(hover_shadow));
    }

    let track = div()
        .id(id)
        .group(id)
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
                .h(px(5.))
                .rounded_full()
                .bg(t.toggle_off_track)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(pct))
                        .rounded_full()
                        .bg(t.accent_core),
                ),
        )
        // macOS-inspired white rounded-pill thumb
        .child(thumb);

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
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(TEXT_CONTROL))
                        .line_height(px(LINE_HEIGHT_CONTROL))
                        .text_color(t.text_secondary)
                        .child(label),
                )
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(TEXT_CONTROL))
                        .line_height(px(LINE_HEIGHT_CONTROL))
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
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_CONTROL))
        .line_height(px(LINE_HEIGHT_CONTROL))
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
