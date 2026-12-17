//! Windows 10/11 native platform integration.
//!
//! - OS version detection via `windows-version`
//! - Transparency & Dark Mode detection via `windows-registry`
//! - Frameless DWM border removal (`DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` on Windows 11,
//!   `DwmExtendFrameIntoClientArea(cyTopHeight = 1)` for `WM_NCCALCSIZE` top-frame cleanup,
//!   and `DWMWA_USE_IMMERSIVE_DARK_MODE` theme sync) via `dwmapi.dll`
//!
//! Frameless titlebar, Snap Layouts, Taskbar icon and DPI handling are provided natively by
//! `gpui-ce` (`gpui_ce_windows`); see `docs/GPUI_UI_GUIDE.md`.

use std::ffi::c_void;

use gpui::Window;
pub mod recycle;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_registry::CURRENT_USER;
use windows_version::OsVersion;

const PERSONALIZE_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub use recycle::recycle_file_to_bin;

const DWMWA_CLOAK: u32 = 13;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWCP_ROUND: u32 = 2;
/// Subtle theme-matched `COLORREF` (`0x00BBGGRR`) outer borders so Windows 11 DWM keeps its
/// native 1px anti-aliased rounded corner stroke instead of jagged un-stroked corners.
const WIN11_BORDER_LIGHT: u32 = 0x00DD_D5D0; // RGB(208, 213, 221)
const WIN11_BORDER_DARK: u32 = 0x0048_3F3A; // RGB(58, 63, 72)

#[repr(C)]
struct Margins {
    cx_left_width: i32,
    cx_right_width: i32,
    cy_top_height: i32,
    cy_bottom_height: i32,
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut c_void,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;

    fn DwmExtendFrameIntoClientArea(hwnd: *mut c_void, p_mar_inset: *const Margins) -> i32;
}

fn hwnd_from_window(window: &Window) -> Option<*mut c_void> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as *mut c_void),
        _ => None,
    }
}

/// Configures native Windows 11 rounded corners (`DWMWCP_ROUND`) and extends the DWM frame
/// `1px` into the top client area to eliminate the `WM_NCCALCSIZE` top non-client line while
/// preserving `WS_THICKFRAME` (native drop shadow, top-edge resize, Aero Snap, and Snap Layouts).
pub fn configure_frameless_window_border(window: &Window, is_win11: bool) {
    let Some(hwnd) = hwnd_from_window(window) else {
        return;
    };
    unsafe {
        if is_win11 {
            let corner_pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner_pref).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
        }
        let margins = Margins {
            cx_left_width: 0,
            cx_right_width: 0,
            cy_top_height: 1,
            cy_bottom_height: 0,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &raw const margins);
    }
}

/// Cloaks or uncloaks the Win32 window via `DWMWA_CLOAK` (`13`).
///
/// While cloaked, DWM suppresses compositing to the screen even when the window is visible and
/// painting its first DirectX 11 frame, preventing an unrendered white frame flash on startup.
/// Non-fatal `DwmSetWindowAttribute` errors are ignored cleanly so a window can never stay stuck.
pub fn set_window_cloaked(window: &Window, cloaked: bool) {
    let Some(hwnd) = hwnd_from_window(window) else {
        return;
    };
    let cloak_flag: i32 = i32::from(cloaked);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&raw const cloak_flag).cast::<c_void>(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Reveals a window created with `WindowOptions { show: false, .. }` only after its first
/// DirectX 11 frame has been rendered and presented, eliminating any startup white flash.
pub fn reveal_window_after_first_frame(window: &mut Window, activate_app: bool) {
    set_window_cloaked(window, true);
    window.set_visible(true);
    window.refresh();
    window.on_next_frame(move |window, _cx| {
        window.on_next_frame(move |window, cx| {
            set_window_cloaked(window, false);
            window.activate();
            if activate_app {
                cx.activate(true);
            }
        });
    });
}

/// Syncs `DWMWA_USE_IMMERSIVE_DARK_MODE` and (on Windows 11) the subtle theme-matched
/// `DWMWA_BORDER_COLOR` whenever Squozi's active Light/Dark theme initializes or changes.
pub fn sync_window_theme_frame(window: &Window, is_win11: bool, is_dark: bool) {
    let Some(hwnd) = hwnd_from_window(window) else {
        return;
    };
    let dark_flag: i32 = i32::from(is_dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_flag).cast::<c_void>(),
            std::mem::size_of::<i32>() as u32,
        );
        if is_win11 {
            let border_color = if is_dark {
                WIN11_BORDER_DARK
            } else {
                WIN11_BORDER_LIGHT
            };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border_color).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

/// Snapshot of relevant Windows visual environment settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsEnvironment {
    pub is_win11: bool,
    pub os_version: OsVersion,
    pub transparency_enabled: bool,
    pub system_dark_mode: bool,
}

impl WindowsEnvironment {
    /// Queries the current Windows OS version, transparency preference, and dark-mode state.
    #[must_use]
    pub fn query() -> Self {
        let os_version = OsVersion::current();
        Self {
            is_win11: is_windows_11(),
            os_version,
            transparency_enabled: is_transparency_enabled(),
            system_dark_mode: is_system_dark_mode(),
        }
    }

    /// Formats a concise OS label (e.g. `"Windows 11 (Build 26100)"` or `"Windows 10 (Build 19045)"`).
    #[must_use]
    #[allow(dead_code)]
    pub fn display_os_label(&self) -> String {
        let family = if self.is_win11 {
            "Windows 11"
        } else {
            "Windows 10"
        };
        format!("{family} (Build {})", self.os_version.build)
    }
}

/// Returns `true` when running on Windows 11 (`>= 10.0.0.22000`).
#[must_use]
pub fn is_windows_11() -> bool {
    OsVersion::current() >= OsVersion::new(10, 0, 0, 22_000)
}

/// Reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\EnableTransparency`.
///
/// Uses safe `windows-registry` API (zero `unsafe`). Defaults to `true` if the key/value
/// cannot be read so startup never panics.
#[must_use]
pub fn is_transparency_enabled() -> bool {
    CURRENT_USER
        .open(PERSONALIZE_SUBKEY)
        .and_then(|key| key.get_u32("EnableTransparency"))
        .map(|v| v != 0)
        .unwrap_or(true)
}

/// Reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`.
///
/// Uses safe `windows-registry` API (zero `unsafe`). Returns `true` when Windows Apps
/// are configured for Dark Mode (`AppsUseLightTheme == 0`). Defaults to `false` (Light).
#[must_use]
pub fn is_system_dark_mode() -> bool {
    CURRENT_USER
        .open(PERSONALIZE_SUBKEY)
        .and_then(|key| key.get_u32("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(false)
}
