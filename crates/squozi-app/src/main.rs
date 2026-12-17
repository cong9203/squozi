//! Squozi Windows Desktop Application — Pure-Rust `gpui-ce = "=0.3.0"` Shell.
//!
//! Startup order (`AGENTS.md` Section 1):
//! 1. `velopack::VelopackApp::build().run()` executes first before GPUI/DirectX initialization.
//! 2. `gpui_platform::application()` creates the native Windows DirectX 11 app.
//! 3. Embedded static `Geist` (`400/500/600/700`) and `Inter` (`400/500/600/700`) TTFs are
//!    registered before the `1200x760` (`min 960x640`) frameless window opens.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod images;
mod platform;
mod ui;
mod workers;

use std::borrow::Cow;
use std::time::Duration;

use gpui::{
    App, Bounds, KeyBinding, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*,
    px, size,
};

use crate::ui::workspace::WORKSPACE_KEY_CONTEXT;
use crate::ui::{FocusNext, FocusPrevious, TogglePreview, ToggleQueue, WorkspaceView};

const EMBEDDED_FONTS: [&[u8]; 8] = [
    include_bytes!("../../../assets/fonts/Geist-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Geist-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Geist-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/Geist-Bold.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Bold.ttf"),
];

fn main() {
    // Mandatory startup order (AGENTS.md Section 1): run Velopack hooks before GPUI/DirectX.
    velopack::VelopackApp::build().run();

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(run_app);
}

fn run_app(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = EMBEDDED_FONTS.iter().map(|b| Cow::Borrowed(*b)).collect();
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!("[Squozi] Warning: failed to register embedded Geist/Inter fonts: {err}");
    }

    cx.bind_keys([
        KeyBinding::new("ctrl-1", ToggleQueue, Some(WORKSPACE_KEY_CONTEXT)),
        KeyBinding::new("ctrl-2", TogglePreview, Some(WORKSPACE_KEY_CONTEXT)),
        KeyBinding::new("tab", FocusNext, Some(WORKSPACE_KEY_CONTEXT)),
        KeyBinding::new("shift-tab", FocusPrevious, Some(WORKSPACE_KEY_CONTEXT)),
    ]);

    let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
    let mut options = WindowOptions::default()
        .window_bounds(WindowBounds::Windowed(bounds))
        .window_min_size(size(px(960.), px(640.)))
        .is_resizable(true)
        .is_minimizable(true)
        .titlebar(Some(TitlebarOptions {
            title: Some("Squozi".into()),
            appears_transparent: true,
            ..Default::default()
        }));
    // Create hidden so DWM dark/rounded/border attributes and Frame 1 paint under DWMWA_CLOAK
    // before the window becomes visible (eliminates the Windows startup white-frame flash).
    options.show = false;

    if let Err(err) = cx.open_window(options, |window, cx| {
        cx.new(|cx| WorkspaceView::new(window, cx))
    }) {
        eprintln!("[Squozi] Fatal startup error: {err}");
        cx.quit();
        return;
    }

    if let Some(raw_ms) = std::env::var_os("SQUOZI_SMOKE_EXIT_MS") {
        let ms = raw_ms
            .to_string_lossy()
            .parse::<u64>()
            .unwrap_or(1000)
            .max(50);
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            cx.update(|cx| {
                eprintln!("[Squozi] Smoke exit complete after {ms}ms");
                cx.quit();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{FONT_NUM, FONT_UI};
    use gpui::{
        Font, FontWeight, GlyphId, GlyphRenderMode, PreparedRasterStyle, RenderGlyphParams,
    };

    #[test]
    fn embedded_geist_and_inter_fonts_resolve_all_four_weights_with_true_proportions() {
        let verified = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let verified_clone = verified.clone();
        gpui_platform::headless().run(move |cx: &mut App| {
            let fonts: Vec<Cow<'static, [u8]>> =
                EMBEDDED_FONTS.iter().map(|b| Cow::Borrowed(*b)).collect();
            cx.text_system()
                .add_fonts(fonts)
                .expect("failed to register EMBEDDED_FONTS");
            let ts = cx.text_system();
            let names = ts.all_font_names();
            assert!(
                names.iter().any(|n| n == FONT_UI) && names.iter().any(|n| n == FONT_NUM),
                "Expected FONT_UI={FONT_UI:?} and FONT_NUM={FONT_NUM:?} in registered fonts"
            );

            let segoe_id = ts.resolve_font(&Font {
                family: "Segoe UI".into(),
                weight: FontWeight::NORMAL,
                ..Default::default()
            });

            // 1. Verify Geist (FONT_UI) resolves all 4 static weights distinctly with zero fallback.
            let mut geist_ids = Vec::new();
            for weight in [
                FontWeight::NORMAL,
                FontWeight::MEDIUM,
                FontWeight::SEMIBOLD,
                FontWeight::BOLD,
            ] {
                let id = ts.resolve_font(&Font {
                    family: FONT_UI.into(),
                    weight,
                    ..Default::default()
                });
                assert_ne!(id, segoe_id, "Geist {weight:?} fell back to Segoe UI");
                assert!(
                    !geist_ids.contains(&id),
                    "Geist {weight:?} resolved to a duplicate FontId: {id:?}"
                );
                geist_ids.push(id);

                let bo = ts.typographic_bounds(id, px(13.0), 'O').unwrap();
                let adv_o = f32::from(ts.advance(id, px(13.0), 'O').unwrap().width);
                let cap_h = f32::from(bo.size.height);
                assert!(
                    adv_o / cap_h >= 0.95,
                    "Geist {weight:?} 'O' advance/capHeight too narrow: {adv_o}/{cap_h}"
                );
            }

            // 2. Verify Inter (FONT_NUM) resolves all 4 static weights distinctly with true proportions.
            let mut inter_ids = Vec::new();
            for weight in [
                FontWeight::NORMAL,
                FontWeight::MEDIUM,
                FontWeight::SEMIBOLD,
                FontWeight::BOLD,
            ] {
                let id = ts.resolve_font(&Font {
                    family: FONT_NUM.into(),
                    weight,
                    ..Default::default()
                });
                assert_ne!(id, segoe_id, "Inter {weight:?} fell back to Segoe UI");
                assert!(
                    !geist_ids.contains(&id),
                    "Inter {weight:?} collided with a Geist FontId: {id:?}"
                );
                assert!(
                    !inter_ids.contains(&id),
                    "Inter {weight:?} resolved to a duplicate FontId: {id:?}"
                );
                inter_ids.push(id);

                assert_eq!(ts.units_per_em(id), 2048);
                let x_h = f32::from(ts.x_height(id, px(13.0)));
                assert!(
                    (x_h - 7.10).abs() < 0.15,
                    "Unexpected Inter x_height at 13px: {x_h}"
                );

                let bo = ts.typographic_bounds(id, px(13.0), 'O').unwrap();
                let adv_o = f32::from(ts.advance(id, px(13.0), 'O').unwrap().width);
                let cap_h = f32::from(bo.size.height);
                assert!(
                    adv_o / cap_h >= 1.0,
                    "Inter {weight:?} 'O' advance/capHeight too narrow: {adv_o}/{cap_h}"
                );
            }

            // Verify DirectWrite rasterization of Inter Medium 'O' (gid=321) is isotropic at 1x/1.25x/1.5x.
            let medium_id = inter_ids[1];
            for scale in [1.0_f32, 1.25, 1.5] {
                for mode in [GlyphRenderMode::Grayscale, GlyphRenderMode::Subpixel] {
                    let glyph = ts
                        .rasterize_glyph(&RenderGlyphParams {
                            font_id: medium_id,
                            glyph_id: GlyphId(321),
                            font_size: px(13.0),
                            subpixel_variant: Default::default(),
                            scale_factor: scale,
                            raster_style: PreparedRasterStyle::independent(mode),
                        })
                        .expect("DirectWrite rasterize_glyph failed");
                    let w = glyph.size.width.0 as f32;
                    let h = glyph.size.height.0 as f32;
                    assert!(
                        w / h >= 0.80,
                        "Rasterized 'O' at scale={scale} mode={mode:?} is vertically stretched: {w}x{h}"
                    );
                }
            }

            verified_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            cx.quit();
        });
        assert!(verified.load(std::sync::atomic::Ordering::SeqCst));
    }
}
