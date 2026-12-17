//! 100% opaque Overwrite Confirmation Modal (`420px`, `12px` radius, `0` glass).
//!
//! Safety rules (`docs/DESIGN_SYSTEM.md` & Brief #05):
//! - `Cancel` is focused by default (`1.5px` solid `accent_core` border).
//! - `Escape` cancels; `Enter` MUST NEVER confirm the destructive overwrite.
//! - Displays exact affected file count and conditional format/extension-change notice.

use std::collections::HashSet;

use gpui::{
    BoxShadow, Div, FocusHandle, FontWeight, MouseButton, Rgba, Stateful, div, prelude::*, px,
};
use squozi_core::CompressionSettings;

use crate::ui::UiCallback;
use crate::ui::primitives::{ButtonKind, FOCUS_RING_PX, button};
use crate::ui::queue_pane::QueueItem;
use crate::ui::theme::{
    FONT_NUM, FONT_UI, LINE_HEIGHT_BODY, LINE_HEIGHT_CONTROL, LINE_HEIGHT_SECTION, RADIUS_CARD,
    RADIUS_CONTROL, TEXT_BODY, TEXT_CONTROL, TEXT_SECTION, Theme, tabular_nums, transparent,
};

/// Computed summary of files affected by a pending `Overwrite` batch run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverwriteSummary {
    pub affected_count: usize,
    pub format_change_count: usize,
    pub sample_conversion: Option<String>,
}

impl OverwriteSummary {
    /// Computes exact affected and format-changing counts for `target_ids`.
    #[must_use]
    pub fn compute(
        items: &[QueueItem],
        target_ids: &HashSet<u64>,
        settings: &CompressionSettings,
    ) -> Self {
        let mut affected_count = 0usize;
        let mut format_change_count = 0usize;
        let mut sample_conversion = None;

        for item in items {
            if !target_ids.contains(&item.id) {
                continue;
            }
            affected_count += 1;
            if let Some(conv) = item.conversion_badge(settings) {
                format_change_count += 1;
                if sample_conversion.is_none() {
                    sample_conversion = Some(conv);
                }
            }
        }

        Self {
            affected_count,
            format_change_count,
            sample_conversion,
        }
    }
}

pub struct OverwriteModalProps<'a> {
    pub theme: &'a Theme,
    pub summary: &'a OverwriteSummary,
    pub cancel_focus: &'a FocusHandle,
    pub on_cancel: UiCallback,
    pub on_confirm: UiCallback,
}

/// Renders the centered 100% opaque Overwrite Confirmation Modal over a `rgba(0,0,0,0.42)` scrim.
#[must_use]
pub fn render_overwrite_modal(props: OverwriteModalProps<'_>) -> Stateful<Div> {
    let t = props.theme;
    let s = props.summary;
    let on_cancel = props.on_cancel;
    let on_confirm = props.on_confirm;

    let file_word = if s.affected_count == 1 {
        "file"
    } else {
        "files"
    };

    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .text_size(px(TEXT_BODY))
                .line_height(px(LINE_HEIGHT_BODY))
                .text_color(t.text_primary)
                .child(
                    div()
                        .font_family(FONT_NUM)
                        .font_features(tabular_nums())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(s.affected_count.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::NORMAL)
                        .child(format!("{file_word} will be overwritten in place.")),
                ),
        )
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.text_secondary)
                .child(
                    "Originals will be moved to the Windows Recycle Bin first. \
                     If moving to the Recycle Bin fails, overwriting is aborted and originals stay intact.",
                ),
        );

    if s.format_change_count > 0 {
        let conv_word = if s.format_change_count == 1 {
            "file"
        } else {
            "files"
        };
        let sample = s
            .sample_conversion
            .as_deref()
            .map(|c| format!(" (e.g., {c})"))
            .unwrap_or_default();
        body = body.child(
            div()
                .px(px(10.))
                .py(px(8.))
                .rounded(px(RADIUS_CONTROL))
                .bg(t.surface_subtle)
                .border_1()
                .border_color(t.border_hairline)
                .font_family(FONT_UI)
                .font_weight(FontWeight::NORMAL)
                .text_size(px(TEXT_CONTROL))
                .line_height(px(LINE_HEIGHT_CONTROL))
                .text_color(t.status_warning)
                .child(format!(
                    "{} {conv_word} will change format/extension{sample}; originals will be recycled and converted files saved alongside.",
                    s.format_change_count
                )),
        );
    }

    let white = Rgba::new(1.0, 1.0, 1.0, 1.0);
    let destructive_bg = t.status_error;
    let destructive_hover = Rgba::new(
        (destructive_bg.red * 0.90).clamp(0.0, 1.0),
        (destructive_bg.green * 0.90).clamp(0.0, 1.0),
        (destructive_bg.blue * 0.90).clamp(0.0, 1.0),
        1.0,
    );

    let actions = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .pt(px(6.))
        .child(
            button(
                t,
                "modal-overwrite-cancel",
                ButtonKind::Secondary,
                None,
                Some("Cancel".into()),
                Some(props.cancel_focus),
            )
            .h(px(32.))
            .px(px(14.))
            .on_click(move |_, w, cx| on_cancel(&(), w, cx)),
        )
        .child(
            div()
                .id("modal-overwrite-confirm")
                .flex()
                .items_center()
                .justify_center()
                .h(px(32.))
                .px(px(14.))
                .rounded(px(RADIUS_CONTROL))
                .border(px(FOCUS_RING_PX))
                .border_color(transparent())
                .bg(destructive_bg)
                .text_color(white)
                .font_family(FONT_UI)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(TEXT_CONTROL))
                .cursor_pointer()
                .hover(move |s| s.bg(destructive_hover))
                .on_click(move |_, w, cx| on_confirm(&(), w, cx))
                .child("Overwrite Files"),
        );

    let dialog = div()
        .id("overwrite-modal-card")
        .w(px(420.))
        .p(px(20.))
        .rounded(px(RADIUS_CARD))
        .bg(t.surface_opaque)
        .border_1()
        .border_color(t.border_control)
        .shadow(vec![
            BoxShadow::new(px(0.), px(12.), Rgba::new(0.0, 0.0, 0.0, 0.30)).blur_radius(px(32.)),
        ])
        .flex()
        .flex_col()
        .gap(px(14.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .font_family(FONT_UI)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(TEXT_SECTION))
                .line_height(px(LINE_HEIGHT_SECTION))
                .text_color(t.text_primary)
                .child("Overwrite Original Files?"),
        )
        .child(body)
        .child(actions);

    div()
        .id("overwrite-modal-scrim")
        .absolute()
        .inset_0()
        .bg(Rgba::new(0.0, 0.0, 0.0, 0.42))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(dialog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use squozi_core::{InputFormat, OutputFormat, QueueItemStatus};
    use std::path::PathBuf;

    fn dummy_item(id: u64, fmt: InputFormat) -> QueueItem {
        QueueItem {
            id,
            path: PathBuf::from(format!("img_{id}.{}", fmt.extension())),
            canonical_path: PathBuf::from(format!("img_{id}.{}", fmt.extension())),
            filename: format!("img_{id}.{}", fmt.extension()),
            relative_subpath: None,
            input_format: fmt,
            original_bytes: 1024,
            preview_compressed_bytes: None,
            preview_format_changed: false,
            status: QueueItemStatus::Pending,
            thumbnail: None,
        }
    }

    #[test]
    fn overwrite_summary_counts_affected_and_format_changes() {
        let items = vec![
            dummy_item(1, InputFormat::Jpeg),
            dummy_item(2, InputFormat::Heic),
            dummy_item(3, InputFormat::Bmp),
            dummy_item(4, InputFormat::Png),
        ];
        let target_ids: HashSet<u64> = [1, 2, 3].into_iter().collect();
        let settings = CompressionSettings {
            output_format: OutputFormat::KeepOriginal,
            ..CompressionSettings::default()
        };

        let summary = OverwriteSummary::compute(&items, &target_ids, &settings);
        assert_eq!(summary.affected_count, 3);
        assert_eq!(summary.format_change_count, 2);
        assert_eq!(summary.sample_conversion.as_deref(), Some("HEIC → JPEG"));
    }
}
