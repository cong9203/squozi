//! Production Card 2 (`fixed 320px`) — Option B Dynamic Compression Controls + Pinned CTA Footer.
//!
//! Each section is built in its own dedicated function so unoptimized debug stack frames on
//! Windows (1 MB default stack) remain small.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Div, FocusHandle, FontWeight, Pixels, Rgba, Window, div, prelude::*, px,
};
use squozi_core::{
    AlphaBackground, ChromaSubsampling, CodecPanelVisibility, CompressionPreset,
    CompressionSettings, CtaState, MetadataMode, OutputFormat, OutputMode, OutputModeKind,
    PngEffort, TargetFormat, WebpEffort,
};

use crate::ui::UiCallback;
use crate::ui::icons::Icon;
use crate::ui::primitives::{
    ButtonKind, FOCUS_RING_PX, button, disabled_button, inline_text_field, quality_slider,
    segment_option, segmented_track, toggle_switch,
};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, RADIUS_CONTROL, RADIUS_ITEM, TEXT_BODY, TEXT_CONTROL,
    TEXT_MICRO, Theme, tabular_nums, transparent, with_alpha,
};
use crate::ui::titlebar::{Card2TopBarProps, render_card2_top_bar};

pub const CARD2_WIDTH: f32 = 320.0;
const FOOTER_HEIGHT: f32 = 86.0;

/// Identifies which inline text field in Card 2 is currently receiving keyboard input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTextField {
    JpegHex,
    SubfolderName,
    SuffixName,
}

/// Identifies which quality slider is being scrubbed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderTarget {
    Jpeg,
    Png,
    Webp,
}

pub struct CompressionControlsProps<'a> {
    pub theme: &'a Theme,
    pub settings: &'a CompressionSettings,
    pub custom_codec_tab: TargetFormat,
    pub output_mode: &'a OutputMode,
    pub cta_state: &'a CtaState,
    pub batch_running: bool,
    pub batch_completed: usize,
    pub batch_total: usize,
    pub update_available: bool,
    pub action_hint: &'a str,
    pub active_text_field: Option<ActiveTextField>,
    pub jpeg_hex_draft: &'a str,
    pub slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub settings_focus: &'a FocusHandle,
    pub cta_focus: &'a FocusHandle,
    pub on_settings: UiCallback,
    pub on_output_format: UiCallback<OutputFormat>,
    pub on_preset: UiCallback<CompressionPreset>,
    pub on_custom_codec_tab: UiCallback<TargetFormat>,
    pub on_slider_start: UiCallback<(SliderTarget, f32)>,
    pub on_jpeg_progressive: UiCallback<bool>,
    pub on_jpeg_subsampling: UiCallback<ChromaSubsampling>,
    pub on_jpeg_alpha_bg: UiCallback<AlphaBackground>,
    pub on_png_lossy: UiCallback<bool>,
    pub on_png_effort: UiCallback<PngEffort>,
    pub on_png_dithering: UiCallback<bool>,
    pub on_webp_lossless: UiCallback<bool>,
    pub on_webp_effort: UiCallback<WebpEffort>,
    pub on_metadata_mode: UiCallback<MetadataMode>,
    pub on_output_mode_kind: UiCallback<OutputModeKind>,
    pub on_browse_custom_folder: UiCallback,
    pub on_toggle_preserve_structure: UiCallback,
    pub on_focus_text_field: UiCallback<Option<ActiveTextField>>,
    pub on_cta: UiCallback,
}

/// Renders Card 2 (`CompressionControls`) with its integrated titleless `40px` caption bar.
#[must_use]
pub fn render_compression_controls(
    props: Box<CompressionControlsProps<'_>>,
    window: &Window,
) -> Div {
    let props = *props;
    let t = props.theme;
    let s = props.settings;
    let on_focus_field = Rc::new(props.on_focus_text_field);

    let top_bar = render_card2_top_bar(
        Card2TopBarProps {
            theme: t,
            update_available: props.update_available,
            settings_focus: props.settings_focus,
            on_settings: props.on_settings,
        },
        window,
    );

    let format_section = render_format_section(t, s.output_format, props.on_output_format);
    let preset_section = render_preset_section(t, s.preset, props.on_preset);
    let codec_panel = render_codec_panel(
        t,
        s,
        props.custom_codec_tab,
        props.active_text_field,
        props.jpeg_hex_draft,
        props.slider_bounds,
        props.on_custom_codec_tab,
        props.on_slider_start,
        props.on_jpeg_progressive,
        props.on_jpeg_subsampling,
        props.on_jpeg_alpha_bg,
        props.on_png_lossy,
        props.on_png_effort,
        props.on_png_dithering,
        props.on_webp_lossless,
        props.on_webp_effort,
        on_focus_field.clone(),
    );
    let metadata_section = render_metadata_section(t, s.metadata_mode, props.on_metadata_mode);
    let save_mode_section = render_save_mode_section(
        t,
        props.output_mode,
        props.active_text_field,
        props.on_output_mode_kind,
        props.on_browse_custom_folder,
        props.on_toggle_preserve_structure,
        on_focus_field,
    );
    let footer = render_cta_footer(
        t,
        props.cta_state,
        props.batch_running,
        props.batch_completed,
        props.batch_total,
        props.action_hint,
        props.cta_focus,
        props.on_cta,
    );

    let mut scroll_body = div()
        .id("controls-scroll-body")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .px(px(16.))
        .pt(px(10.))
        .pb(px(16.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(format_section)
        .child(preset_section);

    if let Some(panel) = codec_panel {
        scroll_body = scroll_body.child(panel);
    }

    scroll_body = scroll_body.child(metadata_section).child(save_mode_section);

    // Non-blurred container wrapper so mid-batch locking never sets `.opacity(< 1.0)` on a
    // `.backdrop_blur(...)` surface (`isolated_target_count == 0`).
    let mut body_wrap = div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .child(scroll_body);
    if props.batch_running {
        body_wrap = body_wrap.child(
            div()
                .id("controls-batch-lock-overlay")
                .absolute()
                .inset_0()
                .bg(with_alpha(t.surface_subtle, 0.42))
                .cursor_default()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        );
    }

    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(transparent())
        .child(top_bar)
        .child(body_wrap)
        .child(footer)
}

#[inline(never)]
fn render_format_section(
    t: &Theme,
    current: OutputFormat,
    on_output_format: UiCallback<OutputFormat>,
) -> AnyElement {
    let on_format = Rc::new(on_output_format);
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Output Format"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-fmt-orig",
                        "Original",
                        current == OutputFormat::KeepOriginal,
                        None,
                    )
                    .on_click({
                        let cb = on_format.clone();
                        move |_, w, cx| cb(&OutputFormat::KeepOriginal, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-fmt-jpeg",
                        "JPEG",
                        current == OutputFormat::Jpeg,
                        None,
                    )
                    .on_click({
                        let cb = on_format.clone();
                        move |_, w, cx| cb(&OutputFormat::Jpeg, w, cx)
                    }),
                )
                .child(
                    segment_option(t, "ctrl-fmt-png", "PNG", current == OutputFormat::Png, None)
                        .on_click({
                            let cb = on_format.clone();
                            move |_, w, cx| cb(&OutputFormat::Png, w, cx)
                        }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-fmt-webp",
                        "WebP",
                        current == OutputFormat::Webp,
                        None,
                    )
                    .on_click(move |_, w, cx| on_format(&OutputFormat::Webp, w, cx)),
                ),
        )
        .into_any_element()
}

#[inline(never)]
fn render_preset_section(
    t: &Theme,
    current: CompressionPreset,
    on_preset_cb: UiCallback<CompressionPreset>,
) -> AnyElement {
    let on_preset = Rc::new(on_preset_cb);
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Preset"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-preset-quality",
                        "Quality",
                        current == CompressionPreset::Quality,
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
                        "ctrl-preset-balanced",
                        "Balanced",
                        current == CompressionPreset::Balanced,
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
                        "ctrl-preset-smallest",
                        "Smallest",
                        current == CompressionPreset::Smallest,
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
                        "ctrl-preset-custom",
                        "Custom",
                        current == CompressionPreset::Custom,
                        None,
                    )
                    .on_click(move |_, w, cx| on_preset(&CompressionPreset::Custom, w, cx)),
                ),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn render_codec_panel(
    t: &Theme,
    s: &CompressionSettings,
    custom_codec_tab: TargetFormat,
    active_text_field: Option<ActiveTextField>,
    jpeg_hex_draft: &str,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    on_custom_codec_tab: UiCallback<TargetFormat>,
    on_slider_start: UiCallback<(SliderTarget, f32)>,
    on_jpeg_progressive: UiCallback<bool>,
    on_jpeg_subsampling: UiCallback<ChromaSubsampling>,
    on_jpeg_alpha_bg: UiCallback<AlphaBackground>,
    on_png_lossy: UiCallback<bool>,
    on_png_effort: UiCallback<PngEffort>,
    on_png_dithering: UiCallback<bool>,
    on_webp_lossless: UiCallback<bool>,
    on_webp_effort: UiCallback<WebpEffort>,
    on_focus_field: Rc<UiCallback<Option<ActiveTextField>>>,
) -> Option<AnyElement> {
    let visibility = s.codec_panel_visibility();
    let active_codec = match visibility {
        CodecPanelVisibility::Hidden => return None,
        CodecPanelVisibility::Tabbed => custom_codec_tab,
        CodecPanelVisibility::Single(fmt) => fmt,
    };

    let mut panel = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(10.))
        .rounded(px(RADIUS_ITEM))
        .bg(t.surface_subtle)
        .border_1()
        .border_color(t.border_hairline);

    if visibility == CodecPanelVisibility::Tabbed {
        let on_tab = Rc::new(on_custom_codec_tab);
        panel = panel.child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-codec-tab-jpeg",
                        "JPEG",
                        active_codec == TargetFormat::Jpeg,
                        None,
                    )
                    .on_click({
                        let cb = on_tab.clone();
                        move |_, w, cx| cb(&TargetFormat::Jpeg, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-codec-tab-png",
                        "PNG",
                        active_codec == TargetFormat::Png,
                        None,
                    )
                    .on_click({
                        let cb = on_tab.clone();
                        move |_, w, cx| cb(&TargetFormat::Png, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-codec-tab-webp",
                        "WebP",
                        active_codec == TargetFormat::Webp,
                        None,
                    )
                    .on_click(move |_, w, cx| on_tab(&TargetFormat::Webp, w, cx)),
                ),
        );
    }

    let body = match active_codec {
        TargetFormat::Jpeg => render_jpeg_controls(
            t,
            s,
            active_text_field,
            jpeg_hex_draft,
            slider_bounds,
            on_slider_start,
            on_jpeg_progressive,
            on_jpeg_subsampling,
            on_jpeg_alpha_bg,
            on_focus_field,
        ),
        TargetFormat::Png => render_png_controls(
            t,
            s,
            slider_bounds,
            on_slider_start,
            on_png_lossy,
            on_png_effort,
            on_png_dithering,
        ),
        TargetFormat::Webp => render_webp_controls(
            t,
            s,
            slider_bounds,
            on_slider_start,
            on_webp_lossless,
            on_webp_effort,
        ),
    };

    Some(panel.child(body).into_any_element())
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn render_jpeg_controls(
    t: &Theme,
    s: &CompressionSettings,
    active_text_field: Option<ActiveTextField>,
    jpeg_hex_draft: &str,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    on_slider_start: UiCallback<(SliderTarget, f32)>,
    on_jpeg_progressive: UiCallback<bool>,
    on_jpeg_subsampling: UiCallback<ChromaSubsampling>,
    on_jpeg_alpha_bg: UiCallback<AlphaBackground>,
    on_focus_field: Rc<UiCallback<Option<ActiveTextField>>>,
) -> AnyElement {
    let resolved = s.resolve_jpeg();
    let on_jpeg_sub = Rc::new(on_jpeg_subsampling);
    let on_jpeg_bg = Rc::new(on_jpeg_alpha_bg);
    let is_custom_bg = matches!(resolved.alpha_background, AlphaBackground::Custom { .. });
    let [r, g, b] = resolved.alpha_background.to_rgb();
    let swatch_rgba = Rgba::new(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    );

    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(quality_slider(
            t,
            "ctrl-jpeg-quality",
            "Quality",
            resolved.quality,
            slider_bounds,
            move |ratio, w, cx| on_slider_start(&(SliderTarget::Jpeg, ratio), w, cx),
        ))
        .child(toggle_row(
            t,
            "ctrl-jpeg-progressive",
            "Progressive",
            resolved.progressive,
            move |w, cx| on_jpeg_progressive(&!resolved.progressive, w, cx),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Chroma Subsampling"))
                .child(
                    segmented_track(t)
                        .child(
                            segment_option(
                                t,
                                "ctrl-jpeg-420",
                                "4:2:0",
                                resolved.subsampling == ChromaSubsampling::Yuv420,
                                None,
                            )
                            .on_click({
                                let cb = on_jpeg_sub.clone();
                                move |_, w, cx| cb(&ChromaSubsampling::Yuv420, w, cx)
                            }),
                        )
                        .child(
                            segment_option(
                                t,
                                "ctrl-jpeg-444",
                                "4:4:4",
                                resolved.subsampling == ChromaSubsampling::Yuv444,
                                None,
                            )
                            .on_click(move |_, w, cx| {
                                on_jpeg_sub(&ChromaSubsampling::Yuv444, w, cx)
                            }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Transparent Background"))
                .child(
                    segmented_track(t)
                        .child(
                            segment_option(
                                t,
                                "ctrl-jpeg-bg-white",
                                "White",
                                resolved.alpha_background == AlphaBackground::White,
                                None,
                            )
                            .on_click({
                                let cb = on_jpeg_bg.clone();
                                move |_, w, cx| cb(&AlphaBackground::White, w, cx)
                            }),
                        )
                        .child(
                            segment_option(
                                t,
                                "ctrl-jpeg-bg-black",
                                "Black",
                                resolved.alpha_background == AlphaBackground::Black,
                                None,
                            )
                            .on_click({
                                let cb = on_jpeg_bg.clone();
                                move |_, w, cx| cb(&AlphaBackground::Black, w, cx)
                            }),
                        )
                        .child(
                            segment_option(t, "ctrl-jpeg-bg-custom", "Custom", is_custom_bg, None)
                                .on_click({
                                    let fallback = AlphaBackground::parse_hex(jpeg_hex_draft)
                                        .unwrap_or(AlphaBackground::Custom {
                                            r: 255,
                                            g: 255,
                                            b: 255,
                                        });
                                    move |_, w, cx| on_jpeg_bg(&fallback, w, cx)
                                }),
                        ),
                ),
        );

    if is_custom_bg {
        col = col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_none()
                        .size(px(24.))
                        .rounded(px(6.))
                        .bg(swatch_rgba)
                        .border_1()
                        .border_color(t.border_control),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        inline_text_field(
                            t,
                            "ctrl-jpeg-hex-input",
                            jpeg_hex_draft,
                            "#FFFFFF",
                            active_text_field == Some(ActiveTextField::JpegHex),
                            true,
                        )
                        .on_click(move |_, w, cx| {
                            on_focus_field(&Some(ActiveTextField::JpegHex), w, cx);
                        }),
                    ),
                ),
        );
    }

    col.into_any_element()
}

#[inline(never)]
fn render_png_controls(
    t: &Theme,
    s: &CompressionSettings,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    on_slider_start: UiCallback<(SliderTarget, f32)>,
    on_png_lossy: UiCallback<bool>,
    on_png_effort_cb: UiCallback<PngEffort>,
    on_png_dithering: UiCallback<bool>,
) -> AnyElement {
    let is_lossy = match s.preset {
        CompressionPreset::Smallest => true,
        CompressionPreset::Quality | CompressionPreset::Balanced => false,
        CompressionPreset::Custom => s.png.lossy,
    };
    let png_effort = match s.preset {
        CompressionPreset::Quality => PngEffort::Balanced,
        CompressionPreset::Balanced => PngEffort::Max,
        CompressionPreset::Smallest => PngEffort::Balanced,
        CompressionPreset::Custom => s.png.effort,
    };
    let png_quality = match s.preset {
        CompressionPreset::Smallest => 75,
        _ => s.png.quality.clamp(1, 100),
    };
    let png_dithering = match s.preset {
        CompressionPreset::Smallest => true,
        _ => s.png.dithering,
    };

    let mut col = div().flex().flex_col().gap(px(10.)).child(toggle_row(
        t,
        "ctrl-png-lossy",
        "Lossy PNG",
        is_lossy,
        move |w, cx| on_png_lossy(&!is_lossy, w, cx),
    ));

    if is_lossy {
        col = col
            .child(quality_slider(
                t,
                "ctrl-png-quality",
                "Quality",
                png_quality,
                slider_bounds,
                move |ratio, w, cx| on_slider_start(&(SliderTarget::Png, ratio), w, cx),
            ))
            .child(toggle_row(
                t,
                "ctrl-png-dithering",
                "Dithering",
                png_dithering,
                move |w, cx| on_png_dithering(&!png_dithering, w, cx),
            ));
    } else {
        let on_png_effort = Rc::new(on_png_effort_cb);
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Effort"))
                .child(
                    segmented_track(t)
                        .child(
                            segment_option(
                                t,
                                "ctrl-png-eff-fast",
                                "Fast",
                                png_effort == PngEffort::Fast,
                                None,
                            )
                            .on_click({
                                let cb = on_png_effort.clone();
                                move |_, w, cx| cb(&PngEffort::Fast, w, cx)
                            }),
                        )
                        .child(
                            segment_option(
                                t,
                                "ctrl-png-eff-bal",
                                "Balanced",
                                png_effort == PngEffort::Balanced,
                                None,
                            )
                            .on_click({
                                let cb = on_png_effort.clone();
                                move |_, w, cx| cb(&PngEffort::Balanced, w, cx)
                            }),
                        )
                        .child(
                            segment_option(
                                t,
                                "ctrl-png-eff-max",
                                "Max",
                                png_effort == PngEffort::Max,
                                None,
                            )
                            .on_click(move |_, w, cx| on_png_effort(&PngEffort::Max, w, cx)),
                        ),
                ),
        );
    }

    col.into_any_element()
}

#[inline(never)]
fn render_webp_controls(
    t: &Theme,
    s: &CompressionSettings,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    on_slider_start: UiCallback<(SliderTarget, f32)>,
    on_webp_lossless: UiCallback<bool>,
    on_webp_effort_cb: UiCallback<WebpEffort>,
) -> AnyElement {
    let resolved = s.resolve_webp();
    let webp_effort = match s.preset {
        CompressionPreset::Quality | CompressionPreset::Balanced => WebpEffort::Balanced,
        CompressionPreset::Smallest => WebpEffort::Max,
        CompressionPreset::Custom => s.webp.effort,
    };

    let mut col = div().flex().flex_col().gap(px(10.)).child(toggle_row(
        t,
        "ctrl-webp-lossless",
        "Lossless",
        resolved.lossless,
        move |w, cx| on_webp_lossless(&!resolved.lossless, w, cx),
    ));

    if resolved.lossless {
        col = col.child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_muted)
                .child("Exact lossless enabled"),
        );
    } else {
        let on_webp_effort = Rc::new(on_webp_effort_cb);
        col = col
            .child(quality_slider(
                t,
                "ctrl-webp-quality",
                "Quality",
                resolved.quality,
                slider_bounds,
                move |ratio, w, cx| on_slider_start(&(SliderTarget::Webp, ratio), w, cx),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(sub_label(t, "Effort"))
                    .child(
                        segmented_track(t)
                            .child(
                                segment_option(
                                    t,
                                    "ctrl-webp-eff-fast",
                                    "Fast",
                                    webp_effort == WebpEffort::Fast,
                                    None,
                                )
                                .on_click({
                                    let cb = on_webp_effort.clone();
                                    move |_, w, cx| cb(&WebpEffort::Fast, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "ctrl-webp-eff-bal",
                                    "Balanced",
                                    webp_effort == WebpEffort::Balanced,
                                    None,
                                )
                                .on_click({
                                    let cb = on_webp_effort.clone();
                                    move |_, w, cx| cb(&WebpEffort::Balanced, w, cx)
                                }),
                            )
                            .child(
                                segment_option(
                                    t,
                                    "ctrl-webp-eff-max",
                                    "Max",
                                    webp_effort == WebpEffort::Max,
                                    None,
                                )
                                .on_click(move |_, w, cx| on_webp_effort(&WebpEffort::Max, w, cx)),
                            ),
                    ),
            );
    }

    col.into_any_element()
}

#[inline(never)]
fn render_metadata_section(
    t: &Theme,
    current: MetadataMode,
    on_metadata_cb: UiCallback<MetadataMode>,
) -> AnyElement {
    let on_metadata = Rc::new(on_metadata_cb);
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Metadata"))
        .child(
            segmented_track(t)
                .child(
                    segment_option(
                        t,
                        "ctrl-meta-gps",
                        "Strip GPS",
                        current == MetadataMode::StripGps,
                        None,
                    )
                    .on_click({
                        let cb = on_metadata.clone();
                        move |_, w, cx| cb(&MetadataMode::StripGps, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-meta-all",
                        "Strip All",
                        current == MetadataMode::StripAll,
                        None,
                    )
                    .on_click({
                        let cb = on_metadata.clone();
                        move |_, w, cx| cb(&MetadataMode::StripAll, w, cx)
                    }),
                )
                .child(
                    segment_option(
                        t,
                        "ctrl-meta-keep",
                        "Keep All",
                        current == MetadataMode::KeepAll,
                        None,
                    )
                    .on_click(move |_, w, cx| on_metadata(&MetadataMode::KeepAll, w, cx)),
                ),
        )
        .into_any_element()
}

#[inline(never)]
fn render_save_mode_section(
    t: &Theme,
    output_mode: &OutputMode,
    active_text_field: Option<ActiveTextField>,
    on_mode_kind_cb: UiCallback<OutputModeKind>,
    on_browse: UiCallback,
    on_preserve: UiCallback,
    on_focus_field: Rc<UiCallback<Option<ActiveTextField>>>,
) -> AnyElement {
    let on_mode_kind = Rc::new(on_mode_kind_cb);
    let active_mode_kind = output_mode.kind();

    let mode_grid = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(4.))
                .child(save_mode_pill(
                    t,
                    "ctrl-save-subfolder",
                    "Subfolder",
                    active_mode_kind == OutputModeKind::Subfolder,
                    {
                        let cb = on_mode_kind.clone();
                        move |w, cx| cb(&OutputModeKind::Subfolder, w, cx)
                    },
                ))
                .child(save_mode_pill(
                    t,
                    "ctrl-save-suffix",
                    "Suffix",
                    active_mode_kind == OutputModeKind::Suffix,
                    {
                        let cb = on_mode_kind.clone();
                        move |w, cx| cb(&OutputModeKind::Suffix, w, cx)
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(4.))
                .child(save_mode_pill(
                    t,
                    "ctrl-save-custom",
                    "Custom Folder",
                    active_mode_kind == OutputModeKind::CustomFolder,
                    {
                        let cb = on_mode_kind.clone();
                        move |w, cx| cb(&OutputModeKind::CustomFolder, w, cx)
                    },
                ))
                .child(save_mode_pill(
                    t,
                    "ctrl-save-overwrite",
                    "Overwrite",
                    active_mode_kind == OutputModeKind::Overwrite,
                    move |w, cx| on_mode_kind(&OutputModeKind::Overwrite, w, cx),
                )),
        );

    let mode_detail = render_save_mode_detail(
        t,
        output_mode,
        active_text_field,
        on_browse,
        on_preserve,
        on_focus_field,
    );

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(section_label(t, "Save Mode"))
        .child(mode_grid)
        .child(mode_detail)
        .into_any_element()
}

#[inline(never)]
fn render_save_mode_detail(
    t: &Theme,
    output_mode: &OutputMode,
    active_text_field: Option<ActiveTextField>,
    on_browse: UiCallback,
    on_preserve: UiCallback,
    on_focus_field: Rc<UiCallback<Option<ActiveTextField>>>,
) -> AnyElement {
    match output_mode {
        OutputMode::Subfolder { name } => div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(sub_label(t, "Subfolder name"))
            .child(
                inline_text_field(
                    t,
                    "ctrl-subfolder-input",
                    name,
                    "Squozi",
                    active_text_field == Some(ActiveTextField::SubfolderName),
                    false,
                )
                .on_click(move |_, w, cx| {
                    on_focus_field(&Some(ActiveTextField::SubfolderName), w, cx);
                }),
            )
            .into_any_element(),
        OutputMode::Suffix { suffix } => div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(sub_label(t, "Filename suffix"))
            .child(
                inline_text_field(
                    t,
                    "ctrl-suffix-input",
                    suffix,
                    "-squozi",
                    active_text_field == Some(ActiveTextField::SuffixName),
                    false,
                )
                .on_click(move |_, w, cx| {
                    on_focus_field(&Some(ActiveTextField::SuffixName), w, cx);
                }),
            )
            .into_any_element(),
        OutputMode::CustomFolder {
            path,
            preserve_structure,
        } => {
            let path_label = path
                .as_deref()
                .map(display_folder_label)
                .unwrap_or_else(|| "No folder selected".to_string());
            let has_path = path.is_some();
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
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
                                .font_family(FONT_UI)
                                .text_size(px(TEXT_CONTROL))
                                .text_color(if has_path {
                                    t.text_primary
                                } else {
                                    t.text_muted
                                })
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(path_label),
                        )
                        .child(
                            button(
                                t,
                                "ctrl-browse-folder",
                                ButtonKind::Secondary,
                                Some(Icon::FolderOpen),
                                Some("Browse".into()),
                                None,
                            )
                            .on_click(move |_, w, cx| on_browse(&(), w, cx)),
                        ),
                )
                .child(toggle_row(
                    t,
                    "ctrl-preserve-structure",
                    "Preserve Folder Structure",
                    *preserve_structure,
                    move |w, cx| on_preserve(&(), w, cx),
                ))
                .into_any_element()
        }
        OutputMode::Overwrite => div()
            .px(px(10.))
            .py(px(8.))
            .rounded(px(RADIUS_CONTROL))
            .bg(t.surface_subtle)
            .border_1()
            .border_color(t.border_hairline)
            .font_family(FONT_UI)
            .font_weight(FontWeight::NORMAL)
            .text_size(px(TEXT_MICRO))
            .text_color(t.status_warning)
            .child("Originals are moved to the Recycle Bin before replacing.")
            .into_any_element(),
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn render_cta_footer(
    t: &Theme,
    cta_state: &CtaState,
    batch_running: bool,
    batch_completed: usize,
    batch_total: usize,
    action_hint: &str,
    cta_focus: &FocusHandle,
    on_cta: UiCallback,
) -> AnyElement {
    let mut inner = div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_center()
        .px(px(14.))
        .gap(px(6.));

    if batch_running {
        let ratio = if batch_total == 0 {
            0.0
        } else {
            (batch_completed as f32 / batch_total as f32).clamp(0.0, 1.0)
        };
        let progress_bar = div()
            .w_full()
            .h(px(4.))
            .rounded_full()
            .bg(t.surface_subtle)
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w(gpui::relative(ratio))
                    .rounded_full()
                    .bg(t.accent_core),
            );
        let cancel_btn = button(
            t,
            "ctrl-cta-cancel",
            ButtonKind::Secondary,
            Some(Icon::Close),
            Some(cta_state.label.clone().into()),
            Some(cta_focus),
        )
        .w_full()
        .h(px(36.))
        .border_color(t.status_error)
        .text_color(t.status_error)
        .on_click(move |_, w, cx| on_cta(&(), w, cx));

        let counter_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .w_full()
            .text_size(px(TEXT_CONTROL))
            .text_color(t.text_secondary)
            .child(
                div()
                    .font_family(FONT_NUM)
                    .font_features(tabular_nums())
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{batch_completed} / {batch_total}")),
            )
            .child(
                div()
                    .font_family(FONT_UI)
                    .font_weight(FontWeight::NORMAL)
                    .text_color(t.text_muted)
                    .child("images processed"),
            );

        inner = inner
            .child(progress_bar)
            .child(cancel_btn)
            .child(counter_row);
    } else {
        let cta_btn = if cta_state.enabled {
            button(
                t,
                "ctrl-cta",
                ButtonKind::Primary,
                Some(Icon::Sparkle),
                Some(cta_state.label.clone().into()),
                Some(cta_focus),
            )
            .w_full()
            .h(px(38.))
            .on_click(move |_, w, cx| on_cta(&(), w, cx))
        } else {
            disabled_button(
                t,
                "ctrl-cta",
                Some(Icon::Sparkle),
                Some(cta_state.label.clone().into()),
                true,
            )
            .w_full()
        };

        inner = inner.child(cta_btn).child(
            div()
                .w_full()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_muted)
                .text_center()
                .truncate()
                .child(action_hint.to_string()),
        );
    }

    div()
        .flex()
        .flex_col()
        .w_full()
        .h(px(FOOTER_HEIGHT))
        .flex_none()
        .bg(transparent())
        .child(inner)
        .into_any_element()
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

fn sub_label(t: &Theme, text: &'static str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::NORMAL)
        .text_size(px(TEXT_CONTROL))
        .text_color(t.text_secondary)
        .child(text)
}

fn toggle_row(
    t: &Theme,
    id: &'static str,
    label: &'static str,
    checked: bool,
    on_toggle: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .w_full()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_secondary)
                .text_ellipsis()
                .child(label),
        )
        .child(toggle_switch(t, id, checked, None).on_click(move |_, w, cx| on_toggle(w, cx)))
}

fn save_mode_pill(
    t: &Theme,
    id: &'static str,
    label: &'static str,
    selected: bool,
    on_click: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    let hover = t.surface_hover;
    let mut el = div()
        .id(id)
        .flex_1()
        .h(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_CONTROL))
        .border(px(FOCUS_RING_PX))
        .border_color(if selected {
            t.accent_border_tint
        } else {
            t.border_hairline
        })
        .bg(if selected {
            t.accent_soft_tint
        } else {
            t.surface_subtle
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
        .on_click(move |_, w, cx| on_click(w, cx))
        .child(label);
    if !selected {
        el = el.hover(move |s| s.bg(hover));
    }
    el
}

fn display_folder_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}
