# GPUI-DE 1.0 release checkpoint

Goal: a native Rust UI SDK for Linux, Windows, and Android, preserving existing
GPUI-DE call sites and the fluent GPUI element API. `Cargo.toml` and
`CHANGELOG.md` stage 1.0.0 locally. Do not tag, push, or publish while the
release gates below remain open.

## Progress

- Baseline: `33e6dca` (`0.1.0`), GPUI Community Edition and GPUI-CE Kit 0.3.0.
- Startup and widgets: `src/app.rs` shares initialization across the simple and
  advanced paths; `src/widgets.rs` exposes the existing Kit implementations.
  Legacy paths and the default Kit icon catalog remain supported. Apps can
  opt into `component` alone for geometric state and action marks without
  embedding the icon catalog.
  A headless SDK test verifies keyboard activation and accessibility
  semantics on a styled, controlled Checkbox. Kit 0.3 needs explicit
  `aria_disabled(true)` to announce a disabled Checkbox.
- Wayland: `src/desktop/wayland.rs` prepares validated layer dimensions and
  panel and wallpaper presets for the existing GPUI-CE backend.
  `layer_shell_version` reported v5 on Plasma without creating a surface.
  `open_layer_window` checks for Layer Shell v4 before requesting on-demand
  keyboard input and installs a raw GPUI root for transparent surfaces.
  Surface behavior on a live compositor is pending.
- Shortcuts: `src/desktop/global_shortcuts.rs` uses XDG Desktop Portal
  sessions on Linux, independently of the Wayland integration. Live binding
  and consent-dialog validation is pending.
- Workspaces: `src/desktop/wayland/workspaces.rs` implements atomic
  `ext-workspace-v1` snapshots and capability-gated requests. The current
  Plasma session does not advertise this protocol; the unsupported path
  was verified without creating a surface. Actions need a compatible test
  compositor.
- Tray: `src/desktop/tray.rs` connects to the existing StatusNotifierWatcher,
  registers a host, and handles item metadata, pixmaps, updates and actions.
  `TrayItem::menu` adds DBusMenu layout, update subscriptions, and event
  forwarding for panels that render their own menus. Live item actions are
  pending.
- Motion: `src/animation/` adds a seekable, reversible playhead, precomputed
  samples, validated editable JSON clips with reload, and analytic inertial
  motion with explicit collision response. `FrameClock` schedules GPUI
  frames only while motion is active; `MotionGesture` transfers recent
  motion into inertia. Clips can be sampled at offsets on a shared timeline.
  `Timeline::sample_baked` interpolates precomputed samples in constant time.
  A headless GPUI window test verifies that playback requests a frame
  and stops at its endpoint.
- WGSL: `src/shaders.rs` and `src/shaders/file.rs` provide CPU-side validation,
  diagnostics, resource reflection, and on-demand reload with the last valid
  source retained. `src/shaders/preview.rs` adds offscreen fragment pipelines,
  uniform and texture binding, composable targets and GPUI image capture.
  `src/effects/liquid_glass.rs` uses these APIs for a rounded refractive lens.
  `Glass` skips its backdrop filter at zero radius. `LiquidGlass` reuses
  the GPU binding while drawing repeated frames from the same input texture.
  Headless Vulkan tests passed two-pass composition, readback, and lens
  refraction with unchanged pixels outside the lens.
- Reload: `src/file_watch.rs` watches the parent directory and reports native
  file events for shader and animation reload, including atomic editor saves.
  `PreviewProgram` validates editor text and compiles its replacement pipeline
  before swapping the displayed version; a Vulkan test checks recovery.
  `WindowPreview` shares GPUI's WGPU device on Linux and FreeBSD and presents
  straight-alpha shader output as a premultiplied GPUI surface without CPU
  readback. A headless Vulkan test covers the presentation conversion.
  Explicit pipeline layouts let hot reload preserve compatible bind groups.
  `examples/shader_preview.rs` shows headless file reload and output.
- Android: `app::android_host` reuses GPUI-CE's Activity lifecycle bridge
  behind the `android-host` feature. `examples/android_host.rs` compiles
  the Rust UI entry point independently of APK packaging.
- Linux verification: headless Vulkan tests cover preview composition, reload,
  presentation alpha and refraction; read-only Wayland and tray probes use the
  running Plasma session. The probes create no surfaces and register no tray host.
  The shader CLI recovered from an invalid atomic save and produced the
  correct RGB frames before and after it. All 32 tests and 21 doctests passed
  on Linux, and Clippy passed for all targets and features on that host.
  Linux and Android Rustdoc passed with warnings and missing docs denied.
- Compatibility: the unmodified `v0.1.0` counter example compiled in a
  separate consumer using 1.0.0 with its default features and fresh registry
  dependency resolution.
- Cross-checks: Android `aarch64-linux-android` passed `cargo check --features
  android-host --lib --examples`. Windows `x86_64-pc-windows-gnu` passed
  `cargo check --lib --examples` with `llvm-windres`, `llvm-dlltool`, and
  `GPUI_RENDER_ALLOW_MISSING_DXBC=1`. All-feature cross-checking stops at
  Tree-sitter's C build without the respective MinGW or Android NDK compiler.
  The Windows override is only for type checking. `Cargo.lock` is generated
  locally and ignored.
- Rust 1.95.0 checked the library and examples on Linux. The base-only and
  component-only feature selections passed Linux checks as well.
- Linux release size: `cargo build --release --example minimal` with the
  compatible default assets produced 58,571,552 bytes on this host, or
  43,585,200 bytes with `objcopy --strip-all`. `nm -C` found no GPUI-DE
  shader or animation symbols in the example. The earlier `component`-only
  baseline was 58,439,496 bytes unstripped.

## Design and upstream reuse

- [GPUI-CE Kit](https://github.com/gpui-ce/gpui-component) and
  [Longbridge GPUI Kit](https://github.com/longbridge/gpui-kit): Apache-2.0
  code. Use the compatible GPUI-CE package already in `Cargo.toml` for
  controls, virtualized lists, tables, dialogs, dock layout, and motion. Check
  documentation and assets separately from source-code licenses.
- [Zed GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui):
  Apache-2.0 per its crate manifest. The editor and other Zed crates have
  independent licenses; check the specific source before reuse.
- [fc-gpui](https://github.com/freefcw/fc-gpui) (Apache-2.0) and
  [fc-ui](https://github.com/freefcw/fc-ui) (MIT): candidates for motion and
  control behavior where compatible Kit implementations are missing.
  [Iced](https://github.com/iced-rs/iced) (MIT) is a reference for separating
  widget presentation from state and events. No source or assets have been
  copied from these reference projects.

## Remaining milestones

1. **Widget coverage and API:** validate real keyboard focus, accessibility
   bridges, styling precedence and widget behavior on each platform. The
   `component`-only default marks cover core controls; apps that use other
   Kit icons should keep the default `assets` feature or supply those icons.
2. **Effects and shaders:** validate GPU previews in a live editor and on
   Windows and Android. GPUI-CE 0.3 does not expose programmable scene passes
   or backdrop textures to applications. Inline refraction, distortion and
   custom scene shaders need an upstream hook or renderer integration.
3. **Animation:** verify input timing and frame pacing in a real window.
4. **Desktop:** extend the existing Linux Layer Shell, input-region and
   fractional-scale backend. Verify roles, focus, monitor selection and VRR.
   Verify portal shortcuts, standard workspaces and tray actions on
   compatible backends. Tray hosting requires an existing StatusNotifierWatcher.
   Keep COSMIC extensions separate; leave COSMIC Comp unchanged.
5. **Performance and release:** measure desktop startup, idle memory, input
   latency and frame pacing in a real window. Use a native Windows build
   with real DXBC output and a linked Android APK on a device or emulator.
   Interactive validation requires permission. Keep the Git tag and registry
   publication pending until these release gates are closed.

## Local release artifact

Run `cargo package --offline` from a clean checkout to build and verify
`target/package/gpui-de-1.0.0.crate` using the cached dependency sources.
The Cargo package contains the public examples, WGSL files, licenses,
changelog, and this checkpoint. Package verification builds on the host
platform; it does not exercise the platform release gates above.
