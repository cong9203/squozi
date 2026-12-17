//! Preview Pane seated inside a distinct `10px`-padded, `10px`-radius inner stage card.
//!
//! Features:
//! - Aspect-preserving `Fit` default zoom via `squozi_core::compute_preview_fit_scale`.
//! - `Ctrl+Wheel` zoom, click-drag pan, and interactive `<>` split handle (`0.06..=0.94`) with
//!   strict pointer drag priority over pan.
//! - Unclipped top-left `Original` and top-right `Compressed` Layer 3 frosted floating pills, plus
//!   centered elevated Layer 3 bottom floating control bar (`Split | Orig | Comp`, `Hold Compare`
//!   eye button + `Space`, `- / % / + / Fit`).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, BoxShadow, Corners, Div, FontWeight, MouseButton, Pixels, Point, RenderImage, Rgba,
    ScrollWheelEvent, canvas, div, point, prelude::*, px, size,
};
use squozi_core::compute_preview_fit_scale;

use crate::mock_data::{PREVIEW_IMAGE_HEIGHT, PREVIEW_IMAGE_WIDTH};
use crate::ui::UiCallback;
use crate::ui::icons::{Icon, icon};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, RADIUS_BADGE, RADIUS_ITEM, TEXT_CONTROL, Theme, tabular_nums, transparent,
    with_alpha,
};

const STAGE_PAD_X: f32 = 24.0;
const STAGE_PAD_Y: f32 = 88.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewViewMode {
    #[default]
    Split,
    Original,
    Compressed,
}

impl PreviewViewMode {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Split, "Split"),
        (Self::Original, "Orig"),
        (Self::Compressed, "Comp"),
    ];
}

pub struct PreviewPaneProps<'a> {
    pub theme: &'a Theme,
    pub queue_visible: bool,
    pub preview_image: Option<&'a Arc<RenderImage>>,
    pub active_original_size: &'a str,
    pub active_compressed_size: &'a str,
    pub active_delta_label: &'a str,
    pub view_mode: PreviewViewMode,
    pub zoom_multiplier: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub split_ratio: f32,
    pub hold_compare_active: bool,
    pub stage_hovered: bool,
    pub stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub on_stage_hover: UiCallback<bool>,
    pub on_pan_start: UiCallback<Point<Pixels>>,
    pub on_split_start: UiCallback<Point<Pixels>>,
    pub on_scroll_wheel: UiCallback<ScrollWheelEvent>,
    pub on_set_view_mode: UiCallback<PreviewViewMode>,
    pub on_hold_compare_start: UiCallback,
    pub on_zoom_out: UiCallback,
    pub on_zoom_in: UiCallback,
    pub on_fit: UiCallback,
}

/// Computes `fit_scale`, `effective_scale`, and `(scaled_w, scaled_h)` for the Preview stage.
#[must_use]
pub fn preview_scale_metrics(
    stage_w: f32,
    stage_h: f32,
    zoom_multiplier: f32,
) -> (f32, f32, f32, f32) {
    let fit_scale = compute_preview_fit_scale(
        stage_w,
        stage_h,
        PREVIEW_IMAGE_WIDTH as f32,
        PREVIEW_IMAGE_HEIGHT as f32,
        STAGE_PAD_X,
        STAGE_PAD_Y,
    );
    let effective_scale = (fit_scale * zoom_multiplier).clamp(0.10, 4.0);
    let scaled_w = (PREVIEW_IMAGE_WIDTH as f32 * effective_scale).round();
    let scaled_h = (PREVIEW_IMAGE_HEIGHT as f32 * effective_scale).round();
    (fit_scale, effective_scale, scaled_w, scaled_h)
}

/// Renders the Preview pane inside Card 1.
#[must_use]
pub fn render_preview_pane(props: PreviewPaneProps<'_>) -> Div {
    let t = props.theme;
    let measured = props.stage_bounds.get();
    // Seed initial stage size on frame 0 before prepaint measures actual bounds.
    let stage_w = if f32::from(measured.size.width) > 1.0 {
        f32::from(measured.size.width)
    } else {
        560.0
    };
    let stage_h = if f32::from(measured.size.height) > 1.0 {
        f32::from(measured.size.height)
    } else {
        580.0
    };

    let (_fit_scale, effective_scale, _scaled_w, _scaled_h) =
        preview_scale_metrics(stage_w, stage_h, props.zoom_multiplier);
    let zoom_pct = (effective_scale * 100.0).round() as u32;

    let split_x = (stage_w * props.split_ratio.clamp(0.06, 0.94)).round();
    let show_split = props.view_mode == PreviewViewMode::Split && !props.hold_compare_active;
    let show_orig_badge = props.hold_compare_active
        || matches!(
            props.view_mode,
            PreviewViewMode::Split | PreviewViewMode::Original
        );
    let show_comp_badge = !props.hold_compare_active
        && matches!(
            props.view_mode,
            PreviewViewMode::Split | PreviewViewMode::Compressed
        );

    let max_badge_w = (stage_w * 0.48 - 16.0).max(88.0);
    let badge_opacity = if props.stage_hovered { 1.0 } else { 0.78 };
    let pill_blur = t.pill_blur();

    let bounds_cell = props.stage_bounds.clone();
    let on_stage_hover = props.on_stage_hover;
    let on_pan_start = props.on_pan_start;
    let on_split_start = props.on_split_start;
    let on_scroll_wheel = props.on_scroll_wheel;

    let mut stage = div()
        .id("preview-stage")
        .group("preview-stage")
        .relative()
        .flex_1()
        .size_full()
        .rounded(px(RADIUS_ITEM))
        .overflow_hidden()
        .bg(t.preview_stage_bg)
        .cursor_grab()
        .on_hover(move |hovered, window, cx| on_stage_hover(hovered, window, cx))
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            on_pan_start(&event.position, window, cx);
        })
        .on_scroll_wheel(move |event, window, cx| {
            on_scroll_wheel(event, window, cx);
        })
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    bounds_cell.set(bounds);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );

    if let Some(preview_img) = props.preview_image {
        let preview_img = preview_img.clone();
        let zoom_multiplier = props.zoom_multiplier;
        let pan_x = props.pan_x;
        let pan_y = props.pan_y;
        stage = stage.child(
            canvas(
                |_, _, _| {},
                move |stage_bounds, _, window, _| {
                    let sw = f32::from(stage_bounds.size.width);
                    let sh = f32::from(stage_bounds.size.height);
                    if sw <= 1.0 || sh <= 1.0 {
                        return;
                    }
                    let (_, _, img_w, img_h) = preview_scale_metrics(sw, sh, zoom_multiplier);
                    let img_x = f32::from(stage_bounds.origin.x) + (sw - img_w) * 0.5 + pan_x;
                    let img_y = f32::from(stage_bounds.origin.y) + (sh - img_h) * 0.5 + pan_y;
                    let image_bounds =
                        Bounds::new(point(px(img_x), px(img_y)), size(px(img_w), px(img_h)));
                    let visible = stage_bounds.intersect(&image_bounds);
                    if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                        return;
                    }
                    // Apply stage corner radii only to corners where the visible image reaches the
                    // stage boundary so zoomed/panned images clip cleanly with zero square bleed
                    // while inset Fit-zoom images keep crisp photo corners.
                    let tol = px(1.0);
                    let r = px(RADIUS_ITEM);
                    let touches_left = visible.origin.x <= stage_bounds.origin.x + tol;
                    let touches_top = visible.origin.y <= stage_bounds.origin.y + tol;
                    let touches_right = visible.origin.x + visible.size.width
                        >= stage_bounds.origin.x + stage_bounds.size.width - tol;
                    let touches_bottom = visible.origin.y + visible.size.height
                        >= stage_bounds.origin.y + stage_bounds.size.height - tol;
                    let corners = Corners {
                        top_left: if touches_left && touches_top {
                            r
                        } else {
                            px(0.)
                        },
                        top_right: if touches_right && touches_top {
                            r
                        } else {
                            px(0.)
                        },
                        bottom_right: if touches_right && touches_bottom {
                            r
                        } else {
                            px(0.)
                        },
                        bottom_left: if touches_left && touches_bottom {
                            r
                        } else {
                            px(0.)
                        },
                    };
                    let _ = window.paint_image(
                        stage_bounds,
                        image_bounds,
                        corners,
                        0.0,
                        preview_img.clone(),
                        0,
                        false,
                    );
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    }

    if show_split {
        let split_tint = Rgba::new(0.0, 0.0, 0.0, 0.043);
        let accent = t.accent_core;
        let line_color = Rgba::new(1.0, 1.0, 1.0, 0.93);
        let line_shadow = Rgba::new(0.0, 0.0, 0.0, 0.40);
        let handle_shadow = Rgba::new(0.0, 0.0, 0.0, 0.27);
        let border_ctrl = t.border_control;
        let txt_primary = t.text_primary;

        stage = stage
            .child(
                div()
                    .absolute()
                    .left(px(split_x))
                    .top(px(0.))
                    .right(px(0.))
                    .bottom(px(0.))
                    .rounded_tr(px(RADIUS_ITEM))
                    .rounded_br(px(RADIUS_ITEM))
                    .bg(split_tint),
            )
            .child(
                div()
                    .id("preview-split-handle")
                    .absolute()
                    .left(px(split_x - 14.0))
                    .top(px(0.))
                    .w(px(28.))
                    .h_full()
                    .cursor_col_resize()
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        cx.stop_propagation();
                        on_split_start(&event.position, window, cx);
                    })
                    .child(
                        div()
                            .absolute()
                            .left(px(13.25))
                            .top(px(0.))
                            .w(px(1.5))
                            .h_full()
                            .bg(line_color)
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(0.), line_shadow).blur_radius(px(4.)),
                            ]),
                    )
                    .child(
                        div()
                            .group("pv-split-knob")
                            .absolute()
                            .left(px(0.))
                            .top(px((stage_h - 28.0).max(0.0) * 0.5))
                            .size(px(28.))
                            .rounded_full()
                            .bg(t.surface_opaque)
                            .border_1()
                            .border_color(border_ctrl)
                            .text_color(txt_primary)
                            .hover(move |s| s.border_color(accent).text_color(accent))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(3.), handle_shadow).blur_radius(px(10.)),
                            ])
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .child(
                                icon(Icon::CaretLeft, 11.0, txt_primary)
                                    .group_hover("pv-split-knob", move |s| s.text_color(accent)),
                            )
                            .child(
                                icon(Icon::CaretRight, 11.0, txt_primary)
                                    .group_hover("pv-split-knob", move |s| s.text_color(accent)),
                            ),
                    ),
            );
    }

    if show_orig_badge {
        let orig_fg = with_alpha(t.text_primary, t.text_primary.alpha * badge_opacity);
        let orig_content = if props.hold_compare_active {
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(orig_fg)
                .whitespace_nowrap()
                .child("Original (Hold)")
        } else if stage_w < 340.0 {
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(orig_fg)
                .whitespace_nowrap()
                .child("Original")
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(orig_fg)
                .whitespace_nowrap()
                .child(div().font_family(FONT_UI).child("Original · "))
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .child(props.active_original_size.to_string()),
                )
        };
        stage = stage.child(
            floating_pill(t, pill_blur, 26.0, RADIUS_BADGE, badge_opacity)
                .absolute()
                .left(px(12.))
                .top(px(12.))
                .max_w(px(max_badge_w))
                .px(px(8.))
                .child(orig_content),
        );
    }

    if show_comp_badge {
        let comp_fg = with_alpha(t.accent_core, t.accent_core.alpha * badge_opacity);
        let comp_metric = if stage_w < 410.0 {
            props.active_delta_label.to_string()
        } else {
            format!(
                "{} ({})",
                props.active_compressed_size, props.active_delta_label
            )
        };
        stage = stage.child(
            floating_pill(t, pill_blur, 26.0, RADIUS_BADGE, badge_opacity)
                .absolute()
                .right(px(12.))
                .top(px(12.))
                .max_w(px(max_badge_w))
                .px(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(comp_fg)
                        .whitespace_nowrap()
                        .child(div().font_family(FONT_UI).child("Compressed · "))
                        .child(
                            div()
                                .font_family(FONT_NUM)
                                .font_features(tabular_nums())
                                .child(comp_metric),
                        ),
                ),
        );
    }

    let bottom_pill = render_bottom_pill(
        t,
        pill_blur,
        stage_w,
        zoom_pct,
        props.view_mode,
        props.hold_compare_active,
        props.on_set_view_mode,
        props.on_hold_compare_start,
        props.on_zoom_out,
        props.on_zoom_in,
        props.on_fit,
    );

    stage = stage
        .child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .bottom(px(12.))
                .flex()
                .justify_center()
                .child(bottom_pill),
        )
        // Topmost unbroken 1px hairline border overlay (zero hitbox; does not block pointer).
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(RADIUS_ITEM))
                .border_1()
                .border_color(t.border_hairline),
        );

    div().flex().flex_col().size_full().bg(transparent()).child(
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .pt(px(4.))
            .pb(px(10.))
            .pl(px(if props.queue_visible { 4.0 } else { 10.0 }))
            .pr(px(10.))
            .flex()
            .child(stage),
    )
}

fn floating_pill(t: &Theme, blur: f32, height: f32, radius: f32, alpha: f32) -> Div {
    let mut pill = div()
        .flex()
        .flex_row()
        .items_center()
        .h(px(height))
        .rounded(px(radius))
        .overflow_hidden()
        .bg(with_alpha(t.pill_bg, t.pill_bg.alpha * alpha))
        .border_1()
        .border_color(with_alpha(t.pill_border, t.pill_border.alpha * alpha));

    let mut shadows = vec![
        BoxShadow::new(
            px(0.),
            px(2.),
            with_alpha(t.pill_shadow, t.pill_shadow.alpha * alpha),
        )
        .blur_radius(px(8.)),
    ];
    if t.effective_glass && blur > 0.0 {
        pill = pill.backdrop_blur(px(blur));
        shadows.push(
            BoxShadow::new(
                px(0.),
                px(1.),
                with_alpha(t.specular_top, t.specular_top.alpha * alpha),
            )
            .blur_radius(px(0.))
            .inset(),
        );
    }
    pill.shadow(shadows)
}

#[allow(clippy::too_many_arguments)]
fn render_bottom_pill(
    t: &Theme,
    pill_blur: f32,
    stage_w: f32,
    zoom_pct: u32,
    view_mode: PreviewViewMode,
    hold_compare_active: bool,
    on_set_view_mode: UiCallback<PreviewViewMode>,
    on_hold_compare_start: UiCallback,
    on_zoom_out: UiCallback,
    on_zoom_in: UiCallback,
    on_fit: UiCallback,
) -> impl IntoElement {
    let on_set_mode = std::rc::Rc::new(on_set_view_mode);
    let hover = t.surface_hover;
    let pressed = t.surface_pressed;

    let mut bar = floating_pill(t, pill_blur, 36.0, RADIUS_ITEM, 1.0)
        .id("preview-bottom-pill")
        .max_w(px((stage_w - 16.0).max(160.0)))
        .px(px(6.))
        .gap(px(3.))
        // Consume clicks on the pill itself so they don't start pan on the stage behind it.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation());

    for (idx, (mode, label)) in PreviewViewMode::ALL.into_iter().enumerate() {
        let active = view_mode == mode;
        let cb = on_set_mode.clone();
        bar = bar.child(
            div()
                .id(("pv-mode", idx))
                .flex()
                .items_center()
                .h(px(26.))
                .px(px(7.))
                .rounded(px(RADIUS_BADGE))
                .border_1()
                .border_color(if active {
                    t.accent_border_tint
                } else {
                    transparent()
                })
                .bg(if active {
                    t.accent_soft_tint
                } else {
                    transparent()
                })
                .text_color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                })
                .font_family(FONT_UI)
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_size(px(TEXT_CONTROL))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| if active { s } else { s.bg(hover) })
                .on_click(move |_, window, cx| cb(&mode, window, cx))
                .child(label),
        );
    }

    let mut hold_btn = div()
        .id("pv-hold-compare")
        .flex()
        .flex_row()
        .items_center()
        .h(px(26.))
        .px(px(7.))
        .gap(px(5.))
        .rounded(px(RADIUS_BADGE))
        .border_1()
        .border_color(if hold_compare_active {
            t.accent_border_tint
        } else {
            transparent()
        })
        .bg(if hold_compare_active {
            t.accent_soft_tint
        } else {
            transparent()
        })
        .text_color(if hold_compare_active {
            t.accent_core
        } else {
            t.text_primary
        })
        .cursor_pointer()
        .hover(move |s| if hold_compare_active { s } else { s.bg(hover) })
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            on_hold_compare_start(&(), window, cx);
        })
        .child(icon(
            Icon::Eye,
            16.0,
            if hold_compare_active {
                t.accent_core
            } else {
                t.text_primary
            },
        ));

    if stage_w >= 420.0 {
        hold_btn = hold_btn.child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child("Compare"),
        );
    }

    bar.child(div().w(px(1.)).h(px(16.)).bg(t.border_hairline))
        .child(hold_btn)
        .child(div().w(px(1.)).h(px(16.)).bg(t.border_hairline))
        .child(
            div()
                .id("pv-zoom-out")
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded(px(RADIUS_BADGE))
                .text_color(t.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .on_click(move |_, window, cx| on_zoom_out(&(), window, cx))
                .child(icon(Icon::Minus, 15.0, t.text_primary)),
        )
        .child(
            div()
                .min_w(px(38.))
                .flex()
                .justify_center()
                .font_family(FONT_NUM)
                .font_features(tabular_nums())
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child(format!("{zoom_pct}%")),
        )
        .child(
            div()
                .id("pv-zoom-in")
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded(px(RADIUS_BADGE))
                .text_color(t.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .on_click(move |_, window, cx| on_zoom_in(&(), window, cx))
                .child(icon(Icon::Plus, 15.0, t.text_primary)),
        )
        .child(
            div()
                .id("pv-zoom-fit")
                .flex()
                .items_center()
                .h(px(26.))
                .px(px(6.))
                .rounded(px(RADIUS_BADGE))
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .on_click(move |_, window, cx| on_fit(&(), window, cx))
                .child("Fit"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_fit_scale_math() {
        // Landscape 960x640 inside 560x580 inner stage with (24, 88) inset padding:
        let (fit, eff, scaled_w, scaled_h) = preview_scale_metrics(560.0, 580.0, 1.0);
        assert!((fit - (536.0 / 960.0)).abs() < 1e-4);
        assert!((eff - fit).abs() < 1e-4);
        assert!(scaled_w <= 537.0);
        assert!(scaled_h <= 493.0);

        // Tall portrait-like stage (360x700) constrains width: (360 - 24) / 960 = 0.35
        let (narrow_fit, _, nw, nh) = preview_scale_metrics(360.0, 700.0, 1.0);
        assert!((narrow_fit - 0.35).abs() < 1e-4);
        assert!((nw - 336.0).abs() <= 1.0);
        assert!((nh - 224.0).abs() <= 1.0);

        // Degenerate tiny/zero/NaN dimensions never panic and clamp cleanly.
        let (zero_fit, zero_eff, zw, zh) = preview_scale_metrics(0.0, 0.0, 1.0);
        assert_eq!(zero_fit, 0.05);
        assert_eq!(zero_eff, 0.10);
        assert_eq!(zw, 96.0);
        assert_eq!(zh, 64.0);

        let (nan_fit, _, _, _) = preview_scale_metrics(f32::NAN, 400.0, 1.0);
        assert_eq!(nan_fit, 0.05);
    }
}
