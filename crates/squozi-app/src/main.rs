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
    App, Bounds, KeyBinding, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, point,
    prelude::*, px, size,
};
use squozi_core::{SavedWindowBounds, load_settings, resolve_settings_paths};

pub const MAIN_DEFAULT_WIDTH: u32 = 1200;
pub const MAIN_DEFAULT_HEIGHT: u32 = 760;
pub const MAIN_MIN_WIDTH: u32 = 960;
pub const MAIN_MIN_HEIGHT: u32 = 640;

/// Clamps persisted window bounds onto the intersecting (or nearest) connected display so
/// Squozi never restores off-screen after disconnecting an external monitor.
#[must_use]
pub fn clamp_saved_window_bounds(
    saved: SavedWindowBounds,
    displays: &[(i32, i32, u32, u32)],
    min_w: u32,
    min_h: u32,
) -> Option<SavedWindowBounds> {
    if displays.is_empty()
        || saved.width < min_w
        || saved.height < min_h
        || saved.x <= -16_000
        || saved.y <= -16_000
    {
        return None;
    }

    let sw = saved.width as i64;
    let sh = saved.height as i64;
    let sx1 = i64::from(saved.x);
    let sy1 = i64::from(saved.y);
    let sx2 = sx1 + sw;
    let sy2 = sy1 + sh;
    let scx = sx1 + sw / 2;
    let scy = sy1 + sh / 2;

    // Pick display with greatest overlap area; if none overlap (disconnected monitor), pick nearest center.
    let mut best_display = displays[0];
    let mut best_overlap: i64 = -1;
    let mut best_dist_sq: i128 = i128::MAX;

    for &d in displays {
        let (dx, dy, dw, dh) = d;
        if dw == 0 || dh == 0 {
            continue;
        }
        let dx1 = i64::from(dx);
        let dy1 = i64::from(dy);
        let dx2 = dx1 + i64::from(dw);
        let dy2 = dy1 + i64::from(dh);
        let ox = (sx2.min(dx2) - sx1.max(dx1)).max(0);
        let oy = (sy2.min(dy2) - sy1.max(dy1)).max(0);
        let overlap = ox * oy;
        if overlap > best_overlap && overlap > 0 {
            best_overlap = overlap;
            best_display = d;
        } else if best_overlap <= 0 {
            let dcx = dx1 + i64::from(dw) / 2;
            let dcy = dy1 + i64::from(dh) / 2;
            let dist_sq = i128::from(scx - dcx).pow(2) + i128::from(scy - dcy).pow(2);
            if dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                best_display = d;
            }
        }
    }

    let (dx, dy, dw, dh) = best_display;
    let width = saved.width.clamp(min_w, dw.max(min_w));
    let height = saved.height.clamp(min_h, dh.max(min_h));
    let max_x = dx + dw.saturating_sub(width) as i32;
    let max_y = dy + dh.saturating_sub(height) as i32;
    let x = saved.x.clamp(dx, max_x.max(dx));
    let y = saved.y.clamp(dy, max_y.max(dy));

    Some(SavedWindowBounds {
        x,
        y,
        width,
        height,
        maximized: saved.maximized,
    })
}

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

    let settings_paths = resolve_settings_paths();
    let loaded = load_settings(&settings_paths);
    let initial_window_bounds = if loaded.settings.remember_window_bounds
        && let Some(saved) = loaded.settings.window_bounds
    {
        let display_rects: Vec<(i32, i32, u32, u32)> = cx
            .displays()
            .into_iter()
            .map(|d| {
                let b = d.visible_bounds();
                (
                    f32::from(b.origin.x).round() as i32,
                    f32::from(b.origin.y).round() as i32,
                    f32::from(b.size.width).max(0.0).round() as u32,
                    f32::from(b.size.height).max(0.0).round() as u32,
                )
            })
            .collect();
        if let Some(clamped) =
            clamp_saved_window_bounds(saved, &display_rects, MAIN_MIN_WIDTH, MAIN_MIN_HEIGHT)
        {
            let rect = Bounds::new(
                point(px(clamped.x as f32), px(clamped.y as f32)),
                size(px(clamped.width as f32), px(clamped.height as f32)),
            );
            if clamped.maximized {
                WindowBounds::Maximized(rect)
            } else {
                WindowBounds::Windowed(rect)
            }
        } else {
            WindowBounds::Windowed(Bounds::centered(
                None,
                size(
                    px(MAIN_DEFAULT_WIDTH as f32),
                    px(MAIN_DEFAULT_HEIGHT as f32),
                ),
                cx,
            ))
        }
    } else {
        WindowBounds::Windowed(Bounds::centered(
            None,
            size(
                px(MAIN_DEFAULT_WIDTH as f32),
                px(MAIN_DEFAULT_HEIGHT as f32),
            ),
            cx,
        ))
    };

    let mut options = WindowOptions::default()
        .window_bounds(initial_window_bounds)
        .window_min_size(size(px(MAIN_MIN_WIDTH as f32), px(MAIN_MIN_HEIGHT as f32)))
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

    #[test]
    fn clamp_saved_window_bounds_recovers_offscreen_and_rejects_minimized() {
        let displays = vec![(0, 0, 1920, 1040)];

        // Off-screen coordinates from a disconnected right-hand monitor clamp back onto primary.
        let offscreen = SavedWindowBounds {
            x: 2400,
            y: 120,
            width: 1200,
            height: 760,
            maximized: false,
        };
        let clamped =
            clamp_saved_window_bounds(offscreen, &displays, MAIN_MIN_WIDTH, MAIN_MIN_HEIGHT)
                .expect("clamped back onto primary display");
        assert_eq!(clamped.x, 1920 - 1200);
        assert_eq!(clamped.y, 120);
        assert_eq!(clamped.width, 1200);
        assert_eq!(clamped.height, 760);

        // Windows minimized/iconic sentinel (-32000, -32000) is rejected.
        let minimized = SavedWindowBounds {
            x: -32_000,
            y: -32_000,
            width: 160,
            height: 28,
            maximized: false,
        };
        assert!(
            clamp_saved_window_bounds(minimized, &displays, MAIN_MIN_WIDTH, MAIN_MIN_HEIGHT)
                .is_none()
        );

        // Valid coordinates on a secondary monitor stay on that monitor.
        let dual = vec![(0, 0, 1920, 1040), (1920, 0, 2560, 1400)];
        let on_second = SavedWindowBounds {
            x: 2100,
            y: 100,
            width: 1280,
            height: 800,
            maximized: true,
        };
        let kept = clamp_saved_window_bounds(on_second, &dual, MAIN_MIN_WIDTH, MAIN_MIN_HEIGHT)
            .expect("stays on second monitor");
        assert_eq!(kept, on_second);
    }
}
