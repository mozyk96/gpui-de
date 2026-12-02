# GPUI-DE 1.0 release checkpoint

Goal: a native Rust UI SDK for Linux, Windows, and Android, preserving existing
GPUI-DE call sites and the fluent GPUI element API. Version `1.0.0` is released
with Linux x86_64 (Wayland) runtime-verified; the remaining cross-platform and
live-desktop validation gates below are tracked for post-1.0 verification.

## Progress

- Baseline: `33e6dca` (`0.1.0`), GPUI Community Edition and GPUI-CE Kit 0.3.0.
- Startup and widgets: `src/app.rs` shares initialization across the simple and
  advanced paths; `src/widgets.rs` exposes the existing Kit implementations.
  Legacy paths and the default Kit icon catalog remain supported. Apps can
  opt into `component` alone for geometric state and action marks without
  embedding the icon catalog.
  Headless SDK tests cover keyboard activation and accessibility semantics
  on a styled, controlled Checkbox, a mixed control layout, and text entry in
  a focused Input. Kit 0.3 needs explicit `aria_disabled(true)` to announce a
  disabled Checkbox.
- Wayland: `src/desktop/wayland.rs` prepares validated layer dimensions and
  panel and wallpaper presets for the existing GPUI-CE backend.
  `layer_shell_version` reported v5 on Plasma without creating a surface.
  `open_layer_window` checks for Layer Shell v4 before requesting on-demand
  keyboard input and installs a raw GPUI root for transparent surfaces.
  The version check reads the active platform connection recorded by the
  embedded backend, so it also works when the compositor supplies
  `WAYLAND_SOCKET` and opens no second connection. The public probe remains
  available before an `App` starts.
  A separate nested KWin 6.8.3 validated a 1200×900 wallpaper, a 1200×32
  panel, output selection and a Layer Shell OnDemand overlay receiving a
  real keyboard event. The ordinary application regained keyboard input
  after returning from the overlay. The protocol trace confirmed the
  wallpaper's empty input region.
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
  forwarding for panels that render their own menus. `TrayHost::close`
  releases the host's session-bus name explicitly. Live item actions are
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
  The [embedded GPUI-CE backend](vendor/gpui-ce/README.md) snapshots the
  current scene layer on the GPU in draw order. Standard Linux and FreeBSD
  builds of `gpui_de::application` and `run` select it automatically;
  applications do not need a Cargo override, helper script, or custom cfg.
  Stock GPUI windows reject scene passes without inserting a primitive.
  `SceneLiquidGlass` keeps one parameter buffer and bind group per lens slot
  and reuses them while the backing texture is unchanged, writing only
  uniform data for animated bounds, optics, and tint. Multiple lenses in one
  frame get distinct slots so their parameters never overwrite each other.
  Each backdrop pass copies only the clipped effect rectangle plus its
  sampling margin instead of the full window.
  The live validation read BGRA `[52, 32, 175, 255]` outside the lens,
  `[94, 132, 86, 255]` at the refracted and blurred edge, and
  `[216, 224, 228, 255]` from the unchanged foreground drawn afterwards.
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
  `examples/android_apk.rs` passed an ARM64 type-check. The native
  Windows DXBC and Android APK workflows are documented in
  [validation/README.md](validation/README.md) and use the tracked lockfile.
  Native Windows compilation and Android APK linking, signing and device
  execution remain unverified on the Linux host.
- Linux verification: headless Vulkan tests cover preview composition, reload,
  presentation alpha and refraction, scene bind-group reuse, and the
  non-blocking readback worker; read-only Wayland and tray probes use the
  running Plasma session. The probes create no surfaces and register no tray host.
  A throwaway example in a nested `kwin_wayland --virtual` session opened a
  layer surface from an inherited `WAYLAND_SOCKET` while `WAYLAND_DISPLAY`
  named no socket, confirming `open_layer_window` reuses the active
  connection.
  The shader CLI recovered from an invalid atomic save and produced the
  correct RGB frames before and after it. All 134 tests (including
  `test-support` and `tree-sitter`), 22 doctests, and the all-feature
  all-target check passed on Linux; Clippy passed for all targets and
  features on that host. Linux and Android Rustdoc passed with warnings and
  missing docs denied. `cargo package --locked --offline --allow-dirty`
  verified a 104-file, 1.5 MiB crate with the embedded backend.
- Interactive Linux verification: a real Kit window accepted pointer and
  Tab/Space interaction. Its animation reached the endpoint and stopped,
  and the displayed WGPU preview handled an invalid atomic edit followed by
  a successful reload. The first-focus setup was added to the fixture so
  its tab order works after changing between Wayland surfaces.
- Compatibility: the unmodified `v0.1.0` counter example compiles in a
  separate consumer using 1.0.0 with default features and the embedded
  backend, and with `component` alone. Its source remains unchanged.
- Cross-checks: Android `aarch64-linux-android` passed `cargo check --features
  android-host --lib --examples`. Windows `x86_64-pc-windows-gnu` passed
  `cargo check --lib --examples` with `llvm-windres`, `llvm-dlltool`, and
  `GPUI_RENDER_ALLOW_MISSING_DXBC=1`. All-feature cross-checking stops at
  Tree-sitter's C build without the respective MinGW or Android NDK compiler.
  The Windows override is only for type checking.
- Rust 1.95.0 checked the library and examples on Linux. The base-only and
  component-only feature selections passed Linux checks as well.
- Linux release size: the current vendored build of
  `cargo build --release --example minimal` with default assets produced
  59,328,400 bytes on this host, or 44,110,080 bytes with
  `objcopy --strip-all`. `nm -C` found no GPUI-DE shader or animation
  symbols in the example. The earlier `component`-only baseline was
  58,439,496 bytes unstripped; the embedded backend accounts for the
  current difference.
- Patched Linux release measurements, nested KWin at 60 Hz: startup to
  GPUI's first frame callback 1,016 ms, injected keyboard event to observed
  callback marker 11.01 ms, handler to callback 9.70 ms. Across 121
  animation intervals, p50 was 16.70 ms, p95 was 17.69 ms, and the maximum
  was 18.74 ms. A five-second idle sample showed zero process CPU ticks and
  zero reported GPU engine time, with 166,424 KiB RSS and 111,023 KiB PSS.
  The earlier patched `minimal` was 58,577,752 bytes (43,590,320 stripped)
  and `live_validation` was 59,856,800 bytes (44,490,288 stripped).
  These are single-host observations; latency ends before display scanout.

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

1. **Widget coverage and API:** validate platform accessibility bridges and
   widget behavior beyond the Linux smoke test on each platform. The
   `component`-only default marks cover core controls; apps that use other
   Kit icons should keep the default `assets` feature or supply those icons.
2. **Effects and shaders:** the embedded WGPU backend is part of ordinary
   Cargo builds. Verify runtime on FreeBSD.
   The Windows Direct3D and Android renderers do not have the scene hook;
   verify their native preview backends.
   Propose the `SceneBackdropPass` hook upstream to `gpui_ce_wgpu` and
   `gpui_ce_linux`. Accepting it would let a later minor release remove
   `vendor/gpui-ce/` and stop compiling a second copy of those backends
   alongside the registry crates. The local source snapshot remains the
   supported path for 1.0.0 because a published dependency cannot apply a
   `[patch.crates-io]` override for its consumers.
3. **Animation:** measure physical input-to-display latency and test frame
   pacing on physical high-refresh and variable-refresh outputs.
4. **Desktop:** validate fractional scale, multiple outputs, and physical VRR.
   The isolated KWin virtual backend requested at scale 1.25 increased the
   output dimensions but only sent `preferred_scale(120)` to GPUI, so it
   did not exercise the fractional-scale path.
   Verify portal shortcuts, standard workspaces and tray actions on
   compatible backends. Tray hosting requires an existing StatusNotifierWatcher.
   Keep COSMIC extensions separate; leave COSMIC Comp unchanged.
5. **Post-1.0 platform validation:** run the native Windows workflow with real
   DXBC output and the linked Android APK on a device or emulator, and verify
   FreeBSD runtime.

## Local release artifact

Run `cargo package --locked --offline` from a clean checkout to build and verify
`target/package/gpui-de-1.0.0.crate` using the cached dependency sources.
The Cargo package contains the embedded backend sources, public examples,
WGSL files, licenses, changelog, and this checkpoint. Package verification
builds on the host platform; it does not exercise the native release gates above.
