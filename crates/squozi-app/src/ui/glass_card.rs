//! GPU-native Raised Luminous Frosted Glass Slab (`docs/GLASS_RENDERING.md`).
//!
//! Back-to-front stack inside one absolutely positioned wrapper:
//! 1. Wrapper: dual outset `BoxShadow` (Wide Lift + Tight Contact) on the squircle footprint.
//! 2. Clipped body: [glass] a squircle-clipped Layer 0 `paint_image` replica (restores the true
//!    backdrop under the shadow footprint because `gpui-ce` outset shadows also tint the interior,
//!    without the rectangular scissor bleed of `overflow_hidden()` + `img()`), a `backdrop_blur`
//!    layer with the vertical sheen, then the card content; [fallback] solid `glass_fallback_bg`.
//! 3. Top-lit inset specular highlight (glass only).
//! 4. Topmost luminous rim (`1.5px` glass / `1px` hairline fallback).
//!
//! Overlays (3, 4) have no id, listeners, cursor or group, so `gpui-ce` never inserts a hitbox
//! for them: they cannot intercept pointer events destined for child controls.

use std::sync::Arc;

use gpui::{
    Bounds, BoxShadow, Corners, Div, Pixels, RenderImage, Size, canvas, div, prelude::*, px,
};

use crate::ui::layer0::layer0_image_bounds;
use crate::ui::theme::{CARD_SMOOTHING, RADIUS_CARD, Theme};

/// Builds a glass card occupying `bounds` (window coordinates) over a `viewport`-sized Layer 0.
#[must_use]
pub fn glass_card(
    t: &Theme,
    bounds: Bounds<Pixels>,
    viewport: Size<Pixels>,
    layer0: &Arc<RenderImage>,
    content: impl IntoElement,
) -> Div {
    let radius = px(RADIUS_CARD);
    let effective = t.effective_glass;

    let shadows = vec![
        BoxShadow::new(px(0.), px(10.), t.shadow_lift).blur_radius(px(28.)),
        BoxShadow::new(px(0.), px(1.), t.shadow_contact)
            .blur_radius(px(4.))
            .spread_radius(px(1.)),
    ];

    let mut body = div()
        .absolute()
        .size_full()
        .rounded(radius)
        .rounded_smoothing(CARD_SMOOTHING)
        .overflow_hidden();
    if effective {
        let layer0_bg = layer0.clone();
        body = body
            .child(
                canvas(
                    |_, _, _| {},
                    move |card_bounds, _, window, _| {
                        let _ = window.paint_image(
                            card_bounds,
                            layer0_image_bounds(viewport),
                            Corners::all(radius),
                            CARD_SMOOTHING,
                            layer0_bg.clone(),
                            0,
                            false,
                        );
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .size_full()
                    .rounded(radius)
                    .rounded_smoothing(CARD_SMOOTHING)
                    .backdrop_blur(px(t.card_blur()))
                    .bg(t.sheen()),
            );
    } else {
        body = body.bg(t.glass_fallback_bg);
    }
    body = body.child(
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(content),
    );

    let card = div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .rounded(radius)
        .rounded_smoothing(CARD_SMOOTHING)
        .shadow(shadows)
        .child(body)
        // Top-lit inner specular highlight (20% for Transparent/Frosted, 10% for Solid/fallback).
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .rounded_smoothing(CARD_SMOOTHING)
                .shadow(vec![
                    BoxShadow::new(px(0.), px(1.5), t.specular_top)
                        .blur_radius(px(2.))
                        .inset(),
                ]),
        );

    card.child(
        div()
            .absolute()
            .inset_0()
            .rounded(radius)
            .rounded_smoothing(CARD_SMOOTHING)
            .border(px(if effective { 1.5 } else { 1.0 }))
            .border_color(if effective {
                t.glass_rim
            } else {
                t.border_hairline
            }),
    )
}

#[cfg(test)]
mod tests {
    use gpui::{
        AtlasTextureId, AtlasTextureKind, AtlasTile, BackdropFilter, Bounds, ContentMask, Corners,
        PolychromeSprite, PrimitiveBatch, Quad, RenderCommand, ScaledFilter, ScaledPixels, Scene,
        TileId, point, size,
    };

    fn dummy_tile() -> AtlasTile {
        AtlasTile {
            texture_id: AtlasTextureId {
                index: 0,
                kind: AtlasTextureKind::Polychrome,
            },
            tile_id: TileId(0),
            padding: 0,
            bounds: Bounds::default(),
        }
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<ScaledPixels> {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(w), ScaledPixels(h)),
        )
    }

    #[test]
    fn glass_card_backdrop_blur_commits_before_child_polychrome_sprites() {
        let mut scene = Scene::default();
        let card = rect(12., 48., 860., 700.);
        let stage = rect(310., 100., 540., 620.);
        let preview_img = rect(330., 180., 500., 340.);
        let pill = rect(322., 112., 120., 24.);
        let card_mask = ContentMask {
            bounds: card,
            ..Default::default()
        };

        // 1. Layer 0 replica inside GlassCard
        scene.insert_primitive(PolychromeSprite {
            order: 0,
            grayscale: false.into(),
            bounds: card,
            content_mask: card_mask,
            corner_radii: Corners::default(),
            corner_smoothing: 0.6,
            tile: dummy_tile(),
            opacity: 1.0,
        });
        // 2. GlassCard backdrop_blur + sheen
        scene.insert_primitive(BackdropFilter {
            bounds: card,
            content_mask: card_mask,
            corner_smoothing: 0.6,
            filters: vec![ScaledFilter::Blur(ScaledPixels(24.0))].into(),
            opacity: 1.0,
            ..Default::default()
        });
        scene.insert_primitive(Quad {
            bounds: card,
            content_mask: card_mask,
            ..Default::default()
        });
        // 3. PreviewPane stage + preview image
        scene.insert_primitive(Quad {
            bounds: stage,
            content_mask: card_mask,
            ..Default::default()
        });
        scene.insert_primitive(PolychromeSprite {
            order: 0,
            grayscale: false.into(),
            bounds: preview_img,
            content_mask: card_mask,
            corner_radii: Corners::default(),
            corner_smoothing: 0.0,
            tile: dummy_tile(),
            opacity: 1.0,
        });
        // 4. Layer 3 Floating Pill backdrop_blur (no Isolated opacity group)
        scene.insert_primitive(BackdropFilter {
            bounds: pill,
            content_mask: card_mask,
            filters: vec![ScaledFilter::Blur(ScaledPixels(24.0))].into(),
            opacity: 1.0,
            ..Default::default()
        });

        scene.finish();

        // Zero full-viewport isolated opacity targets.
        assert_eq!(scene.render_plan().requirements().isolated_target_count, 0);

        // Verify exact batch order: Layer0 -> Card BackdropFilter -> Quads -> Preview -> Pill BackdropFilter.
        let commands = scene.render_commands();
        let card_blur_idx = commands
            .iter()
            .position(|c| matches!(c, RenderCommand::Batch(PrimitiveBatch::BackdropFilters(r)) if r.start == 0))
            .expect("card BackdropFilter batch missing");
        let preview_img_idx = commands
            .iter()
            .position(|c| matches!(c, RenderCommand::Batch(PrimitiveBatch::PolychromeSprites { range, .. }) if range.start == 1))
            .expect("preview PolychromeSprite batch missing");
        let pill_blur_idx = commands
            .iter()
            .position(|c| matches!(c, RenderCommand::Batch(PrimitiveBatch::BackdropFilters(r)) if r.start == 1))
            .expect("pill BackdropFilter batch missing");

        assert!(
            card_blur_idx < preview_img_idx,
            "Card backdrop_blur ({card_blur_idx}) must commit before child preview image ({preview_img_idx})"
        );
        assert!(
            preview_img_idx < pill_blur_idx,
            "Preview image ({preview_img_idx}) must draw before floating pill backdrop_blur ({pill_blur_idx})"
        );
        assert_eq!(scene.backdrop_filters[0].bounds, card);
        assert_eq!(scene.backdrop_filters[1].bounds, pill);
        assert_eq!(scene.backdrop_filters[0].corner_radii, Corners::default());
    }
}
