// The Linux and FreeBSD backend uses the same GPUI types as the registry
// packages. Only platform startup and WGPU scene encoding are local.
#[allow(unsafe_code, unexpected_cfgs, dead_code, unused_imports, clippy::all)]
#[path = "../vendor/gpui-ce/linux/gpui_linux.rs"]
pub(crate) mod platform;

#[allow(unsafe_code, unexpected_cfgs, dead_code, unused_imports, clippy::all)]
#[path = "../vendor/gpui-ce/wgpu/gpui_wgpu.rs"]
pub(crate) mod renderer;
