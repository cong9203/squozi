//! Platform integration layer.
//!
//! Zero `unsafe`: Windowing is handled by `gpui-ce`; only safe registry/version queries live here.

#[cfg(target_os = "windows")]
pub mod windows;
