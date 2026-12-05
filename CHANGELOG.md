# Changelog

## 1.0.0 — release candidate

- Add `.gld` documents with imports, components, styles, themes, breakpoints,
  keyed lists, reactive state, and Hot Reload that retains the previous valid UI.
- Add `app`, `UiApp`, typed state access, and context-free action handlers.
  Keep native GPUI lifecycle, widget, and custom component APIs available.
- Add the `glide` CLI: `new`, `init`, `run`, `build`, `check`, `fmt`, and `doctor`,
  with minimal, desktop, and Android/desktop-preview templates.
- Add explicit Vulkan/OpenGL and GPU selection on Linux and FreeBSD, plus
  renderer diagnostics. The upstream Windows renderer is D3D11; a DX12
  request is rejected explicitly.
- Add Liquid Glass presets and programmable in-scene WGSL effects. Reload
  validates existing GPU targets before replacing a working pipeline. Reuse
  cropped blur textures and bindings, and evict individual cache entries.
- Use stable `.gld` widget IDs and report scene paint and platform errors.
- Add English, Ukrainian, and Russian books and reusable materials and
  shader examples. Retire the pre-release Gallery application.

- First stable release. Linux x86_64 on Wayland is runtime-verified; FreeBSD,
  Windows, and Android keep their existing implementations but their native
  runtime validation remains open. See `README.md` for the support matrix.
- Reuse the scene lens parameter buffer and bind group across animated
  Liquid Glass bounds, optics, and tint changes instead of allocating a new
  GPU buffer on every frame, with a distinct reusable slot for each lens
  drawn in a frame.
- Read the Layer Shell version from the application's active Wayland
  connection, so `open_layer_window` works with `WAYLAND_SOCKET` and does not
  open a second connection.
- Add `TrayHost::close` to release the StatusNotifier host D-Bus name
  explicitly.
- Copy only the clipped backdrop region plus the lens sampling margin for
  scene passes.
- Run preview readback waits on a blocking worker thread so `snapshot` does
  not stall an async executor.
- Keep Liquid Glass tint and rim light visible over fully transparent
  backdrop pixels.
- Share the Liquid Glass sampler setup between offscreen and scene pipelines.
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
