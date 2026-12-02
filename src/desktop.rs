//! Desktop shell integration.
//!
//! The Linux `wayland` module contains portable Wayland protocol support
//! available through GPUI-CE. Compositor-specific extensions belong outside
//! that module.

#[cfg(target_os = "linux")]
pub mod global_shortcuts;
#[cfg(target_os = "linux")]
pub mod tray;
#[cfg(target_os = "linux")]
pub mod wayland;
