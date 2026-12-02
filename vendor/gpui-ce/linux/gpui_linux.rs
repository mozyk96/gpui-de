#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

pub(crate) use linux::active_layer_shell_version;
pub use linux::{current_platform, linux_platform};
