//! Production Card 2 (`fixed 320px`) — Option B Dynamic Compression Controls + Pinned CTA Footer.
//!
//! Each section is built in its own dedicated function so unoptimized debug stack frames on
//! Windows (1 MB default stack) remain small.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, BoxShadow, Div, FocusHandle, FontWeight, MouseButton, Pixels, Rgba, Size,
    Window, canvas, div, prelude::*, px,
};
use squozi_core::{
    AlphaBackground, ChromaSubsampling, CodecPanelVisibility, CompressionPreset,
    CompressionSettings, CtaState, MetadataMode, OutputFormat, OutputMode, OutputModeKind,
    PngEffort, TargetFormat, WebpEffort,
};

use crate::ui::UiCallback;
use crate::ui::icons::{Icon, icon};
use crate::ui::primitives::{
    ButtonKind, ControlAnimState, FOCUS_RING_PX, SegmentOptionItem, button, disabled_button,
    inline_text_field, quality_slider, raised_segmented_control, toggle_switch_animated,
};
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_CONTROL, LINE_HEIGHT_MICRO, RADIUS_CONTROL,
    RADIUS_ITEM, TEXT_BODY, TEXT_CONTROL, TEXT_MICRO, Theme, tabular_nums, transparent, with_alpha,
};
use crate::ui::titlebar::{Card2TopBarProps, render_card2_top_bar};

pub const CARD2_WIDTH: f32 = 320.0;
const FOOTER_HEIGHT: f32 = 86.0;

pub const ANIM_SEG_PRESET: &str = "seg-preset";
pub const ANIM_SEG_FORMAT: &str = "seg-format";
pub const ANIM_SEG_CODEC_TAB: &str = "seg-codec-tab";
pub const ANIM_SEG_JPEG_CHROMA: &str = "seg-jpeg-chroma";
pub const ANIM_SEG_JPEG_MATTE: &str = "seg-jpeg-matte";
pub const ANIM_SEG_PNG_EFFORT: &str = "seg-png-effort";
pub const ANIM_SEG_WEBP_EFFORT: &str = "seg-webp-effort";
pub const ANIM_SEG_METADATA: &str = "seg-metadata";
pub const ANIM_TOGGLE_JPEG_PROGRESSIVE: &str = "ctrl-jpeg-progressive";
pub const ANIM_TOGGLE_PNG_LOSSY: &str = "ctrl-png-lossy";
pub const ANIM_TOGGLE_PNG_DITHERING: &str = "ctrl-png-dithering";
pub const ANIM_TOGGLE_WEBP_LOSSLESS: &str = "ctrl-webp-lossless";
pub const ANIM_TOGGLE_PRESERVE_STRUCTURE: &str = "ctrl-preserve-structure";

fn lookup_anim(
    states: &HashMap<&'static str, ControlAnimState>,
    key: &'static str,
    current_idx: usize,
) -> ControlAnimState {
    states
        .get(key)
        .copied()
        .unwrap_or_else(|| ControlAnimState::static_at(current_idx))
}

/// Returns whether the JPEG codec panel displays a Quality slider (always `true` for MozJPEG).
#[must_use]
pub const fn jpeg_shows_quality_slider() -> bool {
    true
}

/// Returns whether the PNG codec panel displays a Quality slider (`true` only in Lossy mode).
#[must_use]
pub fn png_shows_quality_slider(s: &CompressionSettings) -> bool {
    match s.preset {
        CompressionPreset::Smallest => true,
        CompressionPreset::Quality | CompressionPreset::Balanced => false,
        CompressionPreset::Custom => s.png.lossy,
    }
}

/// Returns whether the WebP codec panel displays a Quality slider (`true` only in Lossy mode).
#[must_use]
pub fn webp_shows_quality_slider(s: &CompressionSettings) -> bool {
    !s.resolve_webp().lossless
}

/// Returns whether the WebP codec panel displays the Effort control (`true` in both Lossy & Lossless).
#[must_use]
pub const fn webp_shows_effort_control() -> bool {
    true
}

fn save_mode_kind_label(kind: OutputModeKind) -> &'static str {
    match kind {
        OutputModeKind::Subfolder => "Subfolder",
        OutputModeKind::Suffix => "Suffix",
        OutputModeKind::CustomFolder => "Custom Folder",
        OutputModeKind::Overwrite => "Overwrite",
    }
}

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
    pub active_slider_target: Option<SliderTarget>,
    pub anim_states: &'a HashMap<&'static str, ControlAnimState>,
    pub save_mode_dropdown_open: bool,
    pub save_mode_trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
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
    pub on_toggle_save_mode_dropdown: UiCallback,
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

    let preset_section = render_preset_section(t, s.preset, props.anim_states, props.on_preset);
    let format_section = render_format_section(
        t,
        s.output_format,
        props.anim_states,
        props.on_output_format,
    );
    let codec_panel = render_codec_panel(
        t,
        s,
        props.custom_codec_tab,
        props.active_text_field,
        props.jpeg_hex_draft,
        props.slider_bounds,
        props.active_slider_target,
        props.anim_states,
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
    let metadata_section = render_metadata_section(
        t,
        s.metadata_mode,
        props.anim_states,
        props.on_metadata_mode,
    );
    let save_mode_section = render_save_mode_section(
        t,
        props.output_mode,
        props.active_text_field,
        props.anim_states,
        props.save_mode_dropdown_open,
        props.save_mode_trigger_bounds,
        props.on_toggle_save_mode_dropdown,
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
        .child(preset_section)
        .child(format_section);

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
    anim_states: &HashMap<&'static str, ControlAnimState>,
    on_output_format: UiCallback<OutputFormat>,
) -> AnyElement {
    let on_format = Rc::new(on_output_format);
    let idx = match current {
        OutputFormat::KeepOriginal => 0,
        OutputFormat::Jpeg => 1,
        OutputFormat::Png => 2,
        OutputFormat::Webp => 3,
    };
    let anim = lookup_anim(anim_states, ANIM_SEG_FORMAT, idx);
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Output Format"))
        .child(raised_segmented_control(
            t,
            ANIM_SEG_FORMAT,
            anim,
            vec![
                SegmentOptionItem {
                    id: "ctrl-fmt-orig",
                    label: "Original",
                    selected: current == OutputFormat::KeepOriginal,
                    on_click: {
                        let cb = on_format.clone();
                        Box::new(move |w, cx| cb(&OutputFormat::KeepOriginal, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-fmt-jpeg",
                    label: "JPEG",
                    selected: current == OutputFormat::Jpeg,
                    on_click: {
                        let cb = on_format.clone();
                        Box::new(move |w, cx| cb(&OutputFormat::Jpeg, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-fmt-png",
                    label: "PNG",
                    selected: current == OutputFormat::Png,
                    on_click: {
                        let cb = on_format.clone();
                        Box::new(move |w, cx| cb(&OutputFormat::Png, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-fmt-webp",
                    label: "WebP",
                    selected: current == OutputFormat::Webp,
                    on_click: Box::new(move |w, cx| on_format(&OutputFormat::Webp, w, cx)),
                },
            ],
        ))
        .into_any_element()
}

#[inline(never)]
fn render_preset_section(
    t: &Theme,
    current: CompressionPreset,
    anim_states: &HashMap<&'static str, ControlAnimState>,
    on_preset_cb: UiCallback<CompressionPreset>,
) -> AnyElement {
    let on_preset = Rc::new(on_preset_cb);
    let idx = match current {
        CompressionPreset::Quality => 0,
        CompressionPreset::Balanced => 1,
        CompressionPreset::Smallest => 2,
        CompressionPreset::Custom => 3,
    };
    let anim = lookup_anim(anim_states, ANIM_SEG_PRESET, idx);
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Preset"))
        .child(raised_segmented_control(
            t,
            ANIM_SEG_PRESET,
            anim,
            vec![
                SegmentOptionItem {
                    id: "ctrl-preset-quality",
                    label: "Quality",
                    selected: current == CompressionPreset::Quality,
                    on_click: {
                        let cb = on_preset.clone();
                        Box::new(move |w, cx| cb(&CompressionPreset::Quality, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-preset-balanced",
                    label: "Balanced",
                    selected: current == CompressionPreset::Balanced,
                    on_click: {
                        let cb = on_preset.clone();
                        Box::new(move |w, cx| cb(&CompressionPreset::Balanced, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-preset-smallest",
                    label: "Smallest",
                    selected: current == CompressionPreset::Smallest,
                    on_click: {
                        let cb = on_preset.clone();
                        Box::new(move |w, cx| cb(&CompressionPreset::Smallest, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-preset-custom",
                    label: "Custom",
                    selected: current == CompressionPreset::Custom,
                    on_click: Box::new(move |w, cx| on_preset(&CompressionPreset::Custom, w, cx)),
                },
            ],
        ))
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
    active_slider_target: Option<SliderTarget>,
    anim_states: &HashMap<&'static str, ControlAnimState>,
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
        let tab_idx = match active_codec {
            TargetFormat::Jpeg => 0,
            TargetFormat::Png => 1,
            TargetFormat::Webp => 2,
        };
        let tab_anim = lookup_anim(anim_states, ANIM_SEG_CODEC_TAB, tab_idx);
        panel = panel.child(raised_segmented_control(
            t,
            ANIM_SEG_CODEC_TAB,
            tab_anim,
            vec![
                SegmentOptionItem {
                    id: "ctrl-codec-tab-jpeg",
                    label: "JPEG",
                    selected: active_codec == TargetFormat::Jpeg,
                    on_click: {
                        let cb = on_tab.clone();
                        Box::new(move |w, cx| cb(&TargetFormat::Jpeg, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-codec-tab-png",
                    label: "PNG",
                    selected: active_codec == TargetFormat::Png,
                    on_click: {
                        let cb = on_tab.clone();
                        Box::new(move |w, cx| cb(&TargetFormat::Png, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-codec-tab-webp",
                    label: "WebP",
                    selected: active_codec == TargetFormat::Webp,
                    on_click: Box::new(move |w, cx| on_tab(&TargetFormat::Webp, w, cx)),
                },
            ],
        ));
    }

    let body = match active_codec {
        TargetFormat::Jpeg => render_jpeg_controls(
            t,
            s,
            active_text_field,
            jpeg_hex_draft,
            slider_bounds,
            active_slider_target == Some(SliderTarget::Jpeg),
            anim_states,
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
            active_slider_target == Some(SliderTarget::Png),
            anim_states,
            on_slider_start,
            on_png_lossy,
            on_png_effort,
            on_png_dithering,
        ),
        TargetFormat::Webp => render_webp_controls(
            t,
            s,
            slider_bounds,
            active_slider_target == Some(SliderTarget::Webp),
            anim_states,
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
    slider_dragging: bool,
    anim_states: &HashMap<&'static str, ControlAnimState>,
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

    let sub_idx = usize::from(resolved.subsampling == ChromaSubsampling::Yuv444);
    let bg_idx = match resolved.alpha_background {
        AlphaBackground::White => 0,
        AlphaBackground::Black => 1,
        AlphaBackground::Custom { .. } => 2,
    };

    let mut col = div().flex().flex_col().gap(px(10.));
    if jpeg_shows_quality_slider() {
        col = col.child(quality_slider(
            t,
            "ctrl-jpeg-quality",
            "Quality",
            resolved.quality,
            slider_dragging,
            slider_bounds,
            move |ratio, w, cx| on_slider_start(&(SliderTarget::Jpeg, ratio), w, cx),
        ));
    }
    col = col
        .child(toggle_row(
            t,
            ANIM_TOGGLE_JPEG_PROGRESSIVE,
            "Progressive",
            resolved.progressive,
            lookup_anim(
                anim_states,
                ANIM_TOGGLE_JPEG_PROGRESSIVE,
                usize::from(resolved.progressive),
            ),
            move |w, cx| on_jpeg_progressive(&!resolved.progressive, w, cx),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Chroma Subsampling"))
                .child(raised_segmented_control(
                    t,
                    ANIM_SEG_JPEG_CHROMA,
                    lookup_anim(anim_states, ANIM_SEG_JPEG_CHROMA, sub_idx),
                    vec![
                        SegmentOptionItem {
                            id: "ctrl-jpeg-420",
                            label: "4:2:0",
                            selected: resolved.subsampling == ChromaSubsampling::Yuv420,
                            on_click: {
                                let cb = on_jpeg_sub.clone();
                                Box::new(move |w, cx| cb(&ChromaSubsampling::Yuv420, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-jpeg-444",
                            label: "4:4:4",
                            selected: resolved.subsampling == ChromaSubsampling::Yuv444,
                            on_click: Box::new(move |w, cx| {
                                on_jpeg_sub(&ChromaSubsampling::Yuv444, w, cx)
                            }),
                        },
                    ],
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Transparent Background"))
                .child(raised_segmented_control(
                    t,
                    ANIM_SEG_JPEG_MATTE,
                    lookup_anim(anim_states, ANIM_SEG_JPEG_MATTE, bg_idx),
                    vec![
                        SegmentOptionItem {
                            id: "ctrl-jpeg-bg-white",
                            label: "White",
                            selected: resolved.alpha_background == AlphaBackground::White,
                            on_click: {
                                let cb = on_jpeg_bg.clone();
                                Box::new(move |w, cx| cb(&AlphaBackground::White, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-jpeg-bg-black",
                            label: "Black",
                            selected: resolved.alpha_background == AlphaBackground::Black,
                            on_click: {
                                let cb = on_jpeg_bg.clone();
                                Box::new(move |w, cx| cb(&AlphaBackground::Black, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-jpeg-bg-custom",
                            label: "Custom",
                            selected: is_custom_bg,
                            on_click: {
                                let fallback = AlphaBackground::parse_hex(jpeg_hex_draft)
                                    .unwrap_or(AlphaBackground::Custom {
                                        r: 255,
                                        g: 255,
                                        b: 255,
                                    });
                                Box::new(move |w, cx| on_jpeg_bg(&fallback, w, cx))
                            },
                        },
                    ],
                )),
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

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn render_png_controls(
    t: &Theme,
    s: &CompressionSettings,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    slider_dragging: bool,
    anim_states: &HashMap<&'static str, ControlAnimState>,
    on_slider_start: UiCallback<(SliderTarget, f32)>,
    on_png_lossy: UiCallback<bool>,
    on_png_effort_cb: UiCallback<PngEffort>,
    on_png_dithering: UiCallback<bool>,
) -> AnyElement {
    let is_lossy = png_shows_quality_slider(s);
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
        ANIM_TOGGLE_PNG_LOSSY,
        "Lossy PNG",
        is_lossy,
        lookup_anim(anim_states, ANIM_TOGGLE_PNG_LOSSY, usize::from(is_lossy)),
        move |w, cx| on_png_lossy(&!is_lossy, w, cx),
    ));

    if is_lossy {
        col = col
            .child(quality_slider(
                t,
                "ctrl-png-quality",
                "Quality",
                png_quality,
                slider_dragging,
                slider_bounds,
                move |ratio, w, cx| on_slider_start(&(SliderTarget::Png, ratio), w, cx),
            ))
            .child(toggle_row(
                t,
                ANIM_TOGGLE_PNG_DITHERING,
                "Dithering",
                png_dithering,
                lookup_anim(
                    anim_states,
                    ANIM_TOGGLE_PNG_DITHERING,
                    usize::from(png_dithering),
                ),
                move |w, cx| on_png_dithering(&!png_dithering, w, cx),
            ));
    } else {
        let on_png_effort = Rc::new(on_png_effort_cb);
        let eff_idx = match png_effort {
            PngEffort::Fast => 0,
            PngEffort::Balanced => 1,
            PngEffort::Max => 2,
        };
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Effort"))
                .child(raised_segmented_control(
                    t,
                    ANIM_SEG_PNG_EFFORT,
                    lookup_anim(anim_states, ANIM_SEG_PNG_EFFORT, eff_idx),
                    vec![
                        SegmentOptionItem {
                            id: "ctrl-png-eff-fast",
                            label: "Fast",
                            selected: png_effort == PngEffort::Fast,
                            on_click: {
                                let cb = on_png_effort.clone();
                                Box::new(move |w, cx| cb(&PngEffort::Fast, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-png-eff-bal",
                            label: "Balanced",
                            selected: png_effort == PngEffort::Balanced,
                            on_click: {
                                let cb = on_png_effort.clone();
                                Box::new(move |w, cx| cb(&PngEffort::Balanced, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-png-eff-max",
                            label: "Max",
                            selected: png_effort == PngEffort::Max,
                            on_click: Box::new(move |w, cx| on_png_effort(&PngEffort::Max, w, cx)),
                        },
                    ],
                )),
        );
    }

    col.into_any_element()
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn render_webp_controls(
    t: &Theme,
    s: &CompressionSettings,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    slider_dragging: bool,
    anim_states: &HashMap<&'static str, ControlAnimState>,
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
        ANIM_TOGGLE_WEBP_LOSSLESS,
        "Lossless",
        resolved.lossless,
        lookup_anim(
            anim_states,
            ANIM_TOGGLE_WEBP_LOSSLESS,
            usize::from(resolved.lossless),
        ),
        move |w, cx| on_webp_lossless(&!resolved.lossless, w, cx),
    ));

    // Strict visibility rule: show Quality slider ONLY in Lossy mode.
    if webp_shows_quality_slider(s) {
        col = col.child(quality_slider(
            t,
            "ctrl-webp-quality",
            "Quality",
            resolved.quality,
            slider_dragging,
            slider_bounds,
            move |ratio, w, cx| on_slider_start(&(SliderTarget::Webp, ratio), w, cx),
        ));
    }

    // Effort is shown in both Lossy and Lossless modes.
    if webp_shows_effort_control() {
        let on_webp_effort = Rc::new(on_webp_effort_cb);
        let eff_idx = match webp_effort {
            WebpEffort::Fast => 0,
            WebpEffort::Balanced => 1,
            WebpEffort::Max => 2,
        };
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(sub_label(t, "Effort"))
                .child(raised_segmented_control(
                    t,
                    ANIM_SEG_WEBP_EFFORT,
                    lookup_anim(anim_states, ANIM_SEG_WEBP_EFFORT, eff_idx),
                    vec![
                        SegmentOptionItem {
                            id: "ctrl-webp-eff-fast",
                            label: "Fast",
                            selected: webp_effort == WebpEffort::Fast,
                            on_click: {
                                let cb = on_webp_effort.clone();
                                Box::new(move |w, cx| cb(&WebpEffort::Fast, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-webp-eff-bal",
                            label: "Balanced",
                            selected: webp_effort == WebpEffort::Balanced,
                            on_click: {
                                let cb = on_webp_effort.clone();
                                Box::new(move |w, cx| cb(&WebpEffort::Balanced, w, cx))
                            },
                        },
                        SegmentOptionItem {
                            id: "ctrl-webp-eff-max",
                            label: "Max",
                            selected: webp_effort == WebpEffort::Max,
                            on_click: Box::new(move |w, cx| {
                                on_webp_effort(&WebpEffort::Max, w, cx)
                            }),
                        },
                    ],
                )),
        );
    }

    col.into_any_element()
}

#[inline(never)]
fn render_metadata_section(
    t: &Theme,
    current: MetadataMode,
    anim_states: &HashMap<&'static str, ControlAnimState>,
    on_metadata_cb: UiCallback<MetadataMode>,
) -> AnyElement {
    let on_metadata = Rc::new(on_metadata_cb);
    let idx = match current {
        MetadataMode::StripGps => 0,
        MetadataMode::StripAll => 1,
        MetadataMode::KeepAll => 2,
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(section_label(t, "Metadata"))
        .child(raised_segmented_control(
            t,
            ANIM_SEG_METADATA,
            lookup_anim(anim_states, ANIM_SEG_METADATA, idx),
            vec![
                SegmentOptionItem {
                    id: "ctrl-meta-gps",
                    label: "Strip GPS",
                    selected: current == MetadataMode::StripGps,
                    on_click: {
                        let cb = on_metadata.clone();
                        Box::new(move |w, cx| cb(&MetadataMode::StripGps, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-meta-all",
                    label: "Strip All",
                    selected: current == MetadataMode::StripAll,
                    on_click: {
                        let cb = on_metadata.clone();
                        Box::new(move |w, cx| cb(&MetadataMode::StripAll, w, cx))
                    },
                },
                SegmentOptionItem {
                    id: "ctrl-meta-keep",
                    label: "Keep All",
                    selected: current == MetadataMode::KeepAll,
                    on_click: Box::new(move |w, cx| on_metadata(&MetadataMode::KeepAll, w, cx)),
                },
            ],
        ))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn render_save_mode_section(
    t: &Theme,
    output_mode: &OutputMode,
    active_text_field: Option<ActiveTextField>,
    anim_states: &HashMap<&'static str, ControlAnimState>,
    dropdown_open: bool,
    trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    on_toggle_dropdown: UiCallback,
    on_browse: UiCallback,
    on_preserve: UiCallback,
    on_focus_field: Rc<UiCallback<Option<ActiveTextField>>>,
) -> AnyElement {
    let active_mode_kind = output_mode.kind();
    let bounds_capture = trigger_bounds.clone();
    let hover_bg = t.glass_btn_hover;
    let pressed_bg = t.glass_btn_pressed;

    let dropdown_trigger = div()
        .id("ctrl-save-mode-dropdown")
        .relative()
        .w_full()
        .h(px(30.))
        .px(px(10.))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .rounded(px(RADIUS_CONTROL))
        .bg(t.glass_btn_bg)
        .border(px(if dropdown_open { FOCUS_RING_PX } else { 1.0 }))
        .border_color(if dropdown_open {
            t.accent_core
        } else {
            t.glass_btn_border
        })
        .shadow(vec![
            BoxShadow::new(px(0.), px(1.), t.glass_btn_shadow).blur_radius(px(4.)),
        ])
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(pressed_bg))
        .on_click(move |_, w, cx| on_toggle_dropdown(&(), w, cx))
        .child(
            canvas(
                move |bounds, _, _| bounds_capture.set(bounds),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.text_primary)
                .whitespace_nowrap()
                .child(save_mode_kind_label(active_mode_kind)),
        )
        .child(icon(Icon::CaretDown, 13.0, t.text_secondary));

    let mode_detail = render_save_mode_detail(
        t,
        output_mode,
        active_text_field,
        anim_states,
        on_browse,
        on_preserve,
        on_focus_field,
    );

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(section_label(t, "Save Mode"))
        .child(dropdown_trigger)
        .child(mode_detail)
        .into_any_element()
}

/// Renders the strictly opaque anchored Save Mode dropdown menu at WorkspaceView root level
/// (never clipped by `overflow_y_scroll()`, zero blur/glass per `AGENTS.md` Section 3).
#[must_use]
pub fn render_save_mode_dropdown_menu(
    t: &Theme,
    active_kind: OutputModeKind,
    trigger_bounds: Bounds<Pixels>,
    viewport: Size<Pixels>,
    on_select: UiCallback<OutputModeKind>,
    on_dismiss: UiCallback,
) -> gpui::Stateful<Div> {
    let menu_h = 4.0 * 30.0 + 8.0 + 2.0; // 4 items + padding + border
    let menu_w = f32::from(trigger_bounds.size.width).max(200.0);
    let left_x = f32::from(trigger_bounds.origin.x);
    let below_y = f32::from(trigger_bounds.bottom()) + 4.0;
    let vp_h = f32::from(viewport.height);
    let top_y = if below_y + menu_h + 8.0 <= vp_h {
        below_y
    } else {
        (f32::from(trigger_bounds.origin.y) - menu_h - 4.0).max(8.0)
    };

    let on_select = Rc::new(on_select);
    let modes = [
        (OutputModeKind::Subfolder, "ctrl-save-opt-subfolder"),
        (OutputModeKind::Suffix, "ctrl-save-opt-suffix"),
        (OutputModeKind::CustomFolder, "ctrl-save-opt-custom"),
        (OutputModeKind::Overwrite, "ctrl-save-opt-overwrite"),
    ];

    let mut menu = div()
        .id("save-mode-dropdown-menu")
        .absolute()
        .left(px(left_x))
        .top(px(top_y))
        .w(px(menu_w))
        .p(px(4.))
        .rounded(px(RADIUS_CONTROL))
        .bg(t.surface_opaque)
        .border_1()
        .border_color(t.border_control)
        .shadow(vec![
            BoxShadow::new(px(0.), px(8.), Rgba::new(0.0, 0.0, 0.0, 0.24)).blur_radius(px(20.)),
            BoxShadow::new(px(0.), px(1.), Rgba::new(0.0, 0.0, 0.0, 0.12)).blur_radius(px(4.)),
        ])
        .flex()
        .flex_col()
        .gap(px(2.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    for (kind, id) in modes {
        let selected = kind == active_kind;
        let hover = t.surface_hover;
        let cb = on_select.clone();
        let mut row = div()
            .id(id)
            .w_full()
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(if selected {
                t.accent_soft_tint
            } else {
                transparent()
            })
            .font_family(FONT_UI)
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_size(px(TEXT_CONTROL))
            .line_height(px(LINE_HEIGHT_CONTROL))
            .text_color(if selected {
                t.text_primary
            } else {
                t.text_secondary
            })
            .cursor_pointer()
            .on_click(move |_, w, cx| cb(&kind, w, cx))
            .child(save_mode_kind_label(kind));
        if selected {
            row = row.child(div().size(px(6.)).rounded_full().bg(t.accent_core));
        } else {
            row = row.hover(move |s| s.bg(hover));
        }
        menu = menu.child(row);
    }

    div()
        .id("save-mode-dropdown-backdrop")
        .absolute()
        .inset_0()
        .size_full()
        .bg(transparent())
        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
            on_dismiss(&(), w, cx);
            cx.stop_propagation();
        })
        .child(menu)
}

#[inline(never)]
fn render_save_mode_detail(
    t: &Theme,
    output_mode: &OutputMode,
    active_text_field: Option<ActiveTextField>,
    anim_states: &HashMap<&'static str, ControlAnimState>,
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
                    ANIM_TOGGLE_PRESERVE_STRUCTURE,
                    "Preserve Folder Structure",
                    *preserve_structure,
                    lookup_anim(
                        anim_states,
                        ANIM_TOGGLE_PRESERVE_STRUCTURE,
                        usize::from(*preserve_structure),
                    ),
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
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(TEXT_MICRO))
            .line_height(px(LINE_HEIGHT_MICRO))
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
                None,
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
                None,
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
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(TEXT_BODY))
        .line_height(px(LINE_HEIGHT_BODY))
        .text_color(t.text_primary)
        .child(text)
}

fn sub_label(t: &Theme, text: &'static str) -> Div {
    div()
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_CONTROL))
        .line_height(px(LINE_HEIGHT_CONTROL))
        .text_color(t.text_secondary)
        .child(text)
}

fn toggle_row(
    t: &Theme,
    id: &'static str,
    label: &'static str,
    checked: bool,
    anim: ControlAnimState,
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
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.text_secondary)
                .text_ellipsis()
                .child(label),
        )
        .child(
            toggle_switch_animated(t, id, checked, anim, None)
                .on_click(move |_, w, cx| on_toggle(w, cx)),
        )
}

fn display_folder_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_quality_slider_visibility_rules() {
        assert!(jpeg_shows_quality_slider());
        assert!(webp_shows_effort_control());

        let mut settings = CompressionSettings::default();

        // Quality & Balanced presets: PNG is lossless (no quality slider), WebP is lossy (shows quality).
        for preset in [CompressionPreset::Quality, CompressionPreset::Balanced] {
            settings.apply_preset(preset);
            assert!(
                !png_shows_quality_slider(&settings),
                "PNG should hide quality slider in {preset:?}"
            );
            assert!(
                webp_shows_quality_slider(&settings),
                "WebP should show quality slider in {preset:?}"
            );
        }

        // Smallest preset: PNG is lossy (shows quality), WebP is lossy (shows quality).
        settings.apply_preset(CompressionPreset::Smallest);
        assert!(png_shows_quality_slider(&settings));
        assert!(webp_shows_quality_slider(&settings));

        // Custom mode: strictly follows lossy/lossless toggles.
        settings.set_png_lossy(false);
        assert!(!png_shows_quality_slider(&settings));
        settings.set_png_lossy(true);
        assert!(png_shows_quality_slider(&settings));

        settings.set_webp_lossless(true);
        assert!(!webp_shows_quality_slider(&settings));
        assert!(webp_shows_effort_control());
        settings.set_webp_lossless(false);
        assert!(webp_shows_quality_slider(&settings));
        assert!(webp_shows_effort_control());
    }
}
