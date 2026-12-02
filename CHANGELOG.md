# Changelog

## 1.0.0 (unreleased)

- Include the GPUI-CE WGPU backend for programmable layer backdrop passes
  and in-scene Liquid Glass in the standard Linux and FreeBSD build, with a
  real nested Wayland validation fixture.
- Add reproducible Windows DXBC and Android NativeActivity APK build
  workflows for native validation.
- Present custom shader output in Linux and FreeBSD GPUI elements without
  GPU readback, with premultiplied alpha for compositing.
- Drive timelines and inertia from GPUI render frames, compose clips on a
  shared timeline, sample baked tracks, and transfer drag velocity into inertia.
- Supply geometric state and action marks for `component`-only builds.

- Added `widgets` as a namespace for GPUI-CE Kit controls and layouts.
- Added `application`, `initialize`, and `open_window_with` for custom
  application lifecycles and native window options.
- Preserve the 0.1 icon catalog by default; applications can opt out with
  `default-features = false` or supply their own `AssetSource`.
- Added Linux Wayland layer-surface, panel and wallpaper window options.
- Added read-only Layer Shell version discovery and checked raw window
  creation, including the version check for on-demand keyboard input.
- Added Wayland workspace discovery, snapshots, and capability-gated actions
  through the standard `ext-workspace-v1` protocol.
- Added Linux global shortcut sessions through XDG Desktop Portal.
- Added Linux StatusNotifier tray host APIs for item discovery, icons,
  updates, actions, and DBusMenu layout and event forwarding.
- Retain the last drawable shader preview when an editor edit fails
  validation or pipeline compilation.
- Added clock-independent keyframe playback with seek, pause, reversal and
  precomputed samples.
- Skip the backdrop filter for zero-radius glass surfaces.
- Added CPU-side WGSL validation, editor diagnostics, resource inspection, and
  file reload that preserves the last valid source on failure.
- Added native offscreen WGSL previews with uniform and texture bindings,
  programmable passes, and GPUI image capture.
- Added a Liquid Glass pass with refraction, blur, tint and rim lighting for
  offscreen textures. Reuse bind groups across repeated frames and across
  shader edits with a compatible explicit layout.
- Added headless WGSL preview and hot reload example.
- Added an optional Android Activity lifecycle bridge and a compilable Rust
  example for a hosted Activity surface.
- Added editable versioned JSON animation clips, preview, and reload.
- Added native file-change notifications for shader and animation hot reload,
  including editor saves that replace a file.
- Added frame-rate-independent gesture inertia with friction, interruption,
  and application-defined bounce points.

## 0.1.0

- Initial GPUI-CE-based toolkit with application startup, themes, dock and
  panel helpers, glass surfaces, and animation helpers.
- Minimal interactive counter example.
