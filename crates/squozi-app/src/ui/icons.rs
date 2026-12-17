//! Embedded MIT Phosphor SVG icons, rendered as theme-tinted masks via `gpui::svg()`.
//!
//! In `gpui-ce = "=0.3.0"`, `Svg::paint` checks `style.text.color` on the `Svg` element itself
//! (it does NOT inherit `text_color` from parent `div()`s). [`icon`] therefore requires an
//! explicit color so untinted/invisible icons are impossible at compile time.

use gpui::{Rgba, Svg, prelude::*, px, svg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    SidebarSimple,
    FilePlus,
    FolderPlus,
    Gear,
    Minus,
    Plus,
    Square,
    Copy,
    Close,
    SquaresFour,
    List,
    Trash,
    FolderOpen,
    CaretLeft,
    CaretRight,
    CaretDown,
    Eye,
    UploadSimple,
    Image,
    SlidersHorizontal,
    Palette,
    ShieldCheck,
    Gauge,
    Info,
    SpinnerRing,
}

macro_rules! phosphor {
    ($name:literal) => {
        &include_bytes!(concat!("../../../../assets/icons/phosphor/", $name))[..]
    };
}

impl Icon {
    #[cfg(test)]
    pub const ALL: &'static [Self] = &[
        Self::SidebarSimple,
        Self::FilePlus,
        Self::FolderPlus,
        Self::Gear,
        Self::Minus,
        Self::Plus,
        Self::Square,
        Self::Copy,
        Self::Close,
        Self::SquaresFour,
        Self::List,
        Self::Trash,
        Self::FolderOpen,
        Self::CaretLeft,
        Self::CaretRight,
        Self::CaretDown,
        Self::Eye,
        Self::UploadSimple,
        Self::Image,
        Self::SlidersHorizontal,
        Self::Palette,
        Self::ShieldCheck,
        Self::Gauge,
        Self::Info,
        Self::SpinnerRing,
    ];

    #[must_use]
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::SidebarSimple => phosphor!("sidebar-simple-bold.svg"),
            Self::FilePlus => phosphor!("file-plus-bold.svg"),
            Self::FolderPlus => phosphor!("folder-plus-bold.svg"),
            Self::Gear => phosphor!("gear-bold.svg"),
            Self::Minus => phosphor!("minus-bold.svg"),
            Self::Plus => phosphor!("plus-bold.svg"),
            Self::Square => phosphor!("square-bold.svg"),
            Self::Copy => phosphor!("copy-bold.svg"),
            Self::Close => phosphor!("x-bold.svg"),
            Self::SquaresFour => phosphor!("squares-four-bold.svg"),
            Self::List => phosphor!("list-bold.svg"),
            Self::Trash => phosphor!("trash-bold.svg"),
            Self::FolderOpen => phosphor!("folder-open-bold.svg"),
            Self::CaretLeft => phosphor!("caret-left-bold.svg"),
            Self::CaretRight => phosphor!("caret-right-bold.svg"),
            Self::CaretDown => phosphor!("caret-down-bold.svg"),
            Self::Eye => phosphor!("eye-bold.svg"),
            Self::UploadSimple => phosphor!("upload-simple-bold.svg"),
            Self::Image => phosphor!("image-bold.svg"),
            Self::SlidersHorizontal => phosphor!("sliders-horizontal-bold.svg"),
            Self::Palette => phosphor!("palette-bold.svg"),
            Self::ShieldCheck => phosphor!("shield-check-bold.svg"),
            Self::Gauge => phosphor!("gauge-bold.svg"),
            Self::Info => phosphor!("info-bold.svg"),
            Self::SpinnerRing => phosphor!("spinner-ring.svg"),
        }
    }
}

/// A square icon of `size` logical px tinted with `color`.
#[must_use]
pub fn icon(icon: Icon, size: f32, color: Rgba) -> Svg {
    svg()
        .data(icon.bytes())
        .size(px(size))
        .text_color(color)
        .flex_none()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::{AssetRegistry, SvgRenderer};

    use super::*;

    #[test]
    fn all_embedded_phosphor_svgs_parse_and_rasterize_non_empty() {
        let renderer = SvgRenderer::new(Arc::new(AssetRegistry::default()));
        for &glyph in Icon::ALL {
            let bytes = glyph.bytes();
            assert!(!bytes.is_empty(), "{glyph:?} SVG bytes must be non-empty");
            let text = std::str::from_utf8(bytes)
                .unwrap_or_else(|err| panic!("{glyph:?} is not valid UTF-8: {err}"));
            assert!(
                text.contains("<svg"),
                "{glyph:?} does not contain an <svg root element"
            );

            let image = renderer
                .render_single_frame(bytes, 1.0)
                .unwrap_or_else(|err| panic!("{glyph:?} failed to rasterize: {err}"));
            assert_eq!(image.frame_count(), 1, "{glyph:?} should have 1 frame");
            let size = image.size(0);
            assert!(
                size.width.0 > 0 && size.height.0 > 0,
                "{glyph:?} rasterized to zero size: {size:?}"
            );
            let pixels = image
                .as_bytes(0)
                .unwrap_or_else(|| panic!("{glyph:?} missing frame 0 bytes"));
            let has_visible_alpha = pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0);
            assert!(
                has_visible_alpha,
                "{glyph:?} rasterized with all-transparent alpha"
            );
        }
    }
}
