# Glide 1.0.0

Crates: [`glide-ui`](https://crates.io/crates/glide-ui/1.0.0) (framework) and
[`glide-cli`](https://crates.io/crates/glide-cli/1.0.0) (`glide` executable).
Minimum Rust version: 1.95. License: Apache-2.0.

```sh
cargo install glide-cli --version 1.0.0
glide new hello
cd hello
glide run
```

- Start a declarative application with `app("My App").load("ui/main.gld").run()`.
  Use Rust state, event handlers, components, and styles with disk or embedded UI.
- Develop with `glide run`, validate projects with `glide check`, and build
  release binaries with `glide build`. The CLI uses Cargo.
- On Linux and FreeBSD, request Vulkan/OpenGL and select a GPU. Compose Liquid
  Glass and custom WGSL over the scene. An invalid shader edit keeps the last
  working pipeline.
- Continue to use native GPUI views, controls, and platform integrations.

Linux x86_64 Wayland window rendering was tested on Vulkan and OpenGL. X11
and FreeBSD did not receive dedicated runtime tests. Windows D3D11 was
cross-type-checked for Windows GNU without native DXBC assets or a native
runtime test. Android ARM64 was cross-checked; APK packaging and device
execution were outside the final audit.

Windows WGPU migration, DirectX 12, Metal, WebGPU, 3D, and extensive
optimization are deferred. See the
[verification record](https://github.com/mozyk96/glide/blob/v1.0.0/validation/GLIDE.md)
for details.

See the [changelog](https://github.com/mozyk96/glide/blob/v1.0.0/CHANGELOG.md)
and the Glide Books in
[English](https://github.com/mozyk96/glide/blob/v1.0.0/docs/en/book.md),
[Ukrainian](https://github.com/mozyk96/glide/blob/v1.0.0/docs/uk/book.md), and
[Russian](https://github.com/mozyk96/glide/blob/v1.0.0/docs/ru/book.md).
