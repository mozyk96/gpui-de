# Glide 1.0.0 release candidate

Crates: `glide-ui` (framework) and `glide-cli` (`glide` executable).
Minimum Rust version: 1.95. License: Apache-2.0.

- Start a declarative application with `app("My App").load("ui/main.gld").run()`.
  Use Rust state, event handlers, components, and styles with disk or embedded UI.
- Develop with `glide run`, validate projects with `glide check`, and build
  release binaries with `glide build`. The CLI uses Cargo.
- On Linux and FreeBSD, request Vulkan/OpenGL and select a GPU. Compose Liquid
  Glass and custom WGSL over the scene. An invalid shader edit keeps the last
  working pipeline.
- Continue to use native GPUI views, controls, and platform integrations.

KDE Wayland rendering was exercised on both Vulkan and OpenGL. Windows GNU
type-checking does not build the native DXBC assets. The upstream Windows
renderer uses D3D11, and **native Windows runtime testing has not been
performed**. DX12 selection requires an upstream WGPU window integration.
Refer to the [verification record](validation/GLIDE.md) for other platforms.

See the [changelog](CHANGELOG.md) and the Books in [English](docs/en/book.md),
[Ukrainian](docs/uk/book.md), and [Russian](docs/ru/book.md).
