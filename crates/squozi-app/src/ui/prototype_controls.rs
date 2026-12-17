//! Decoupled Card 2 (`fixed 320px`) — Titleless Caption Bar + Locked Appearance Controls.
//!
//! Designed so Brief #03 swaps `PrototypeControls` out for real Compression Controls without
//! modifying layout or glass primitives.

use std::rc::Rc;

use gpui::{Div, FocusHandle, FontWeight, Window, div, prelude::*, px};
use squozi_core::{AccentColor, CanvasTone, ResolvedTheme, SurfaceStyle, ThemeMode};

use crate::ui::UiCallback;
use crate::ui::icons::Icon;
use crate::ui::primitives::{
    ButtonKind, accent_swatch, button, segment_option, segmented_track, toggle_switch,
};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, RADIUS_ITEM, TEXT_BODY, TEXT_CONTROL, TEXT_MICRO, Theme,
    from_core, tabular_nums, transparent,
};
use crate::ui::titlebar::{Card2TopBarProps, render_card2_top_bar};

pub const CARD2_WIDTH: f32 = 320.0;
const FOOTER_HEIGHT: f32 = 86.0;

pub struct PrototypeControlsProps<'a> {
    pub theme: &'a Theme,
    pub resolved_theme: ResolvedTheme,
    pub theme_mode: ThemeMode,
    pub accent: AccentColor,
    pub surface_style: SurfaceStyle,
    pub ambient_tint_enabled: bool,
    pub force_transparency_off: bool,
    pub canvas_tone: CanvasTone,
    pub backdrop_status_label: &'a str,
    pub os_environment_label: &'a str,
    pub window_metrics_label: &'a str,
    pub last_dnd_event: &'a str,
    pub action_hint: &'a str,
    pub queue_count: usize,
    pub settings_focus: &'a FocusHandle,
    pub theme_focus: &'a [FocusHandle; 3],
    pub accent_focus: &'a [FocusHandle; 7],
    pub surface_focus: &'a [FocusHandle; 3],
    pub ambient_tint_focus: &'a FocusHandle,
    pub tone_focus: &'a [FocusHandle; 2],
    pub trans_focus: &'a [FocusHandle; 2],
    pub cta_focus: &'a FocusHandle,
    pub on_settings: UiCallback,
    pub on_theme_mode: UiCallback<ThemeMode>,
    pub on_accent: UiCallback<AccentColor>,
    pub on_surface_style: UiCallback<SurfaceStyle>,
    pub on_toggle_ambient_tint: UiCallback,
    pub on_canvas_tone: UiCallback<CanvasTone>,
    pub on_simulated_transparency: UiCallback<bool>,
    pub on_cta: UiCallback,
}

/// Renders Card 2 (`PrototypeControls`) with its integrated titleless `44px` caption bar.
#[must_use]
pub fn render_prototype_controls(props: PrototypeControlsProps<'_>, window: &Window) -> Div {
    let t = props.theme;
    let on_theme = Rc::new(props.on_theme_mode);
    let on_accent = Rc::new(props.on_accent);
    let on_surface = Rc::new(props.on_surface_style);
    let on_toggle_ambient = props.on_toggle_ambient_tint;
    let on_tone = Rc::new(props.on_canvas_tone);
    let on_sim_trans = Rc::new(props.on_simulated_transparency);
    let on_cta = props.on_cta;

    let top_bar = render_card2_top_bar(
        Card2TopBarProps {
            theme: t,
            settings_focus: props.settings_focus,
            on_settings: props.on_settings,
        },
        window,
    );

    // 1. Theme segmented control
    let theme_section = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Theme"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-theme-light",
                        "Light",
                        props.theme_mode == ThemeMode::Light,
                        Some(&props.theme_focus[0]),
                    )
                    .on_click({
                        let cb = on_theme.clone();
                        move |_, w, cx| cb(&ThemeMode::Light, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-theme-dark",
                        "Dark",
                        props.theme_mode == ThemeMode::Dark,
                        Some(&props.theme_focus[1]),
                    )
                    .on_click({
                        let cb = on_theme.clone();
                        move |_, w, cx| cb(&ThemeMode::Dark, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-theme-system",
                        "System",
                        props.theme_mode == ThemeMode::System,
                        Some(&props.theme_focus[2]),
                    )
                    .on_click(move |_, w, cx| on_theme(&ThemeMode::System, w, cx)),
                ),
        );

    // 2. 7 WCAG AA Accent swatches
    let mut swatches_row = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full();
    for (idx, accent) in AccentColor::ALL.into_iter().enumerate() {
        let swatch_color = from_core(accent.palette(props.resolved_theme).core);
        let cb = on_accent.clone();
        swatches_row = swatches_row.child(
            accent_swatch(
                t,
                ("ctrl-accent", idx),
                swatch_color,
                props.accent == accent,
                props.accent_focus.get(idx),
            )
            .on_click(move |_, w, cx| cb(&accent, w, cx)),
        );
    }

    let accent_section = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(section_label(t, "Accent Color"))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_secondary)
                        .child(props.accent.display_name()),
                ),
        )
        .child(swatches_row);

    // 3. Surface Style (Transparent | Frosted | Solid)
    let surface_section = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Surface Style"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-surface-transparent",
                        "Transparent",
                        props.surface_style == SurfaceStyle::Transparent,
                        Some(&props.surface_focus[0]),
                    )
                    .on_click({
                        let cb = on_surface.clone();
                        move |_, w, cx| cb(&SurfaceStyle::Transparent, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-surface-frosted",
                        "Frosted",
                        props.surface_style == SurfaceStyle::Frosted,
                        Some(&props.surface_focus[1]),
                    )
                    .on_click({
                        let cb = on_surface.clone();
                        move |_, w, cx| cb(&SurfaceStyle::Frosted, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-surface-solid",
                        "Solid",
                        props.surface_style == SurfaceStyle::Solid,
                        Some(&props.surface_focus[2]),
                    )
                    .on_click(move |_, w, cx| on_surface(&SurfaceStyle::Solid, w, cx)),
                ),
        );

    // 4. Ambient Tint On/Off toggle
    let ambient_tint_section = div()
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
                .gap(px(2.))
                .child(section_label(t, "Ambient Tint"))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_muted)
                        .text_ellipsis()
                        .child("Internal canvas accent glow"),
                ),
        )
        .child(
            toggle_switch(
                t,
                "ctrl-ambient-tint-toggle",
                props.ambient_tint_enabled,
                Some(props.ambient_tint_focus),
            )
            .on_click(move |_, w, cx| on_toggle_ambient(&(), w, cx)),
        );

    // 5. Canvas Tone (Subtle | Deep Tinted)
    let canvas_tone_section = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Canvas Tone"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-tone-subtle",
                        "Subtle",
                        props.canvas_tone == CanvasTone::Subtle,
                        Some(&props.tone_focus[0]),
                    )
                    .on_click({
                        let cb = on_tone.clone();
                        move |_, w, cx| cb(&CanvasTone::Subtle, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-tone-deep",
                        "Deep Tinted",
                        props.canvas_tone == CanvasTone::DeepTinted,
                        Some(&props.tone_focus[1]),
                    )
                    .on_click(move |_, w, cx| on_tone(&CanvasTone::DeepTinted, w, cx)),
                ),
        );

    // 6. Simulated OS Transparency (prototype verification control)
    let sim_trans_section = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Simulated OS Transparency"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-trans-sys",
                        "System",
                        !props.force_transparency_off,
                        Some(&props.trans_focus[0]),
                    )
                    .on_click({
                        let cb = on_sim_trans.clone();
                        move |_, w, cx| cb(&false, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-trans-off",
                        "Force Off",
                        props.force_transparency_off,
                        Some(&props.trans_focus[1]),
                    )
                    .on_click(move |_, w, cx| on_sim_trans(&true, w, cx)),
                ),
        );

    // 7. Compact Live Telemetry Readout Card
    let telemetry_card = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(12.))
        .rounded(px(RADIUS_ITEM))
        .bg(t.surface_subtle)
        .border_1()
        .border_color(t.border_hairline)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(telemetry_kicker(t, "EFFECTIVE BACKDROP STATUS"))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(if t.effective_glass {
                            t.status_saved
                        } else {
                            t.status_warning
                        })
                        .child(props.backdrop_status_label.to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_secondary)
                        .text_ellipsis()
                        .child(props.os_environment_label.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_muted)
                        .text_ellipsis()
                        .child(props.window_metrics_label.to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(telemetry_kicker(t, "LAST OS DRAG & DROP"))
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_primary)
                        .child(props.last_dnd_event.to_string()),
                ),
        );

    let scroll_body = div()
        .id("controls-scroll-body")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .px(px(16.))
        .pt(px(8.))
        .pb(px(16.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(theme_section)
        .child(accent_section)
        .child(surface_section)
        .child(ambient_tint_section)
        .child(canvas_tone_section)
        .child(sim_trans_section)
        .child(telemetry_card);

    let footer = div()
        .flex()
        .flex_col()
        .w_full()
        .h(px(FOOTER_HEIGHT))
        .flex_none()
        .bg(transparent())
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .justify_center()
                .px(px(14.))
                .gap(px(6.))
                .child(
                    button(
                        t,
                        "ctrl-cta",
                        ButtonKind::Primary,
                        Some(Icon::Sparkle),
                        None,
                        Some(props.cta_focus),
                    )
                    .w_full()
                    .h(px(38.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(div().font_family(FONT_UI).child("Compress ("))
                            .child(
                                div()
                                    .font_family(FONT_NUM)
                                    .font_features(tabular_nums())
                                    .child(props.queue_count.to_string()),
                            )
                            .child(div().font_family(FONT_UI).child(") · CTA Test")),
                    )
                    .on_click(move |_, w, cx| on_cta(&(), w, cx)),
                )
                .child(
                    div()
                        .w_full()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text_muted)
                        .text_center()
                        .text_ellipsis()
                        .child(props.action_hint.to_string()),
                ),
        );

    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(transparent())
        .child(top_bar)
        .child(scroll_body)
        .child(footer)
}

fn section_label(t: &Theme, text: &'static str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_BODY))
        .line_height(px(LINE_HEIGHT_BODY))
        .text_color(t.text_primary)
        .child(text)
}

fn telemetry_kicker(t: &Theme, text: &'static str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_MICRO))
        .text_color(t.text_muted)
        .child(text)
}
