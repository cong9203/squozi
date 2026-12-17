//! Pure-Rust `gpui-ce = "=0.3.0"` UI shell for Squozi.

pub mod compression_controls;
pub mod glass_card;
pub mod icons;
pub mod layer0;
pub mod overwrite_modal;
pub mod preview_pane;
pub mod primitives;
pub mod queue_pane;
pub mod settings_window;
pub mod theme;
pub mod titlebar;
pub mod workspace;

use gpui::{App, Window, actions};

actions!(
    squozi,
    [ToggleQueue, TogglePreview, FocusNext, FocusPrevious]
);

/// Shared callback signature matching `Context::listener` closures.
pub type UiCallback<T = ()> = Box<dyn Fn(&T, &mut Window, &mut App) + 'static>;

pub use workspace::WorkspaceView;
