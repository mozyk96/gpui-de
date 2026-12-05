# Glide

Glide is a Rust UI framework built on GPUI Community Edition. Define UI in
`.gld` and connect it to Rust state and actions, or use the native Rust API
directly.

[English Book](docs/en/book.md) · [Українська](docs/uk/book.md) ·
[Русский](docs/ru/book.md) · [Rust API reference](https://docs.rs/glide-ui)

Run `cargo run --example glide_gallery` to explore controls, responsive
layout, theming, and effects. Add `-- --watch` to use Hot Reload. Build and
check the local HTML documentation site with `bash validation/docs.sh`.

## Installation

```toml
[dependencies]
glide-ui = "1.0"
```

For a local checkout, use `glide-ui = { path = "../glide" }` instead. Rust 1.95
or newer is required. Linux builds require the usual Wayland/X11, fontconfig
and graphics development libraries.

```rust,no_run
use glide_ui::prelude::*;

struct Hello;
impl Render for Hello {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().items_center().justify_center()
            .child("Hello from Glide")
    }
}
fn main() {
    glide_ui::run(LaunchOptions::new("Hello").dark(), |_, cx| cx.new(|_| Hello));
}
```

Run the examples from the repository:

```sh
cargo run --example minimal
cargo run --example shader_preview -- examples/gradient.wgsl > gradient.ppm
```

The shader example runs without a window. Pass `--watch` to append a PPM
frame after each accepted save; compilation errors are printed to stderr.

## Platform support

Glide retains the GPUI-DE platform implementations. See
[Glide migration verification](validation/GLIDE.md) for the new code.
The table below records the prior GPUI-DE 1.0.0 validation baseline. See
[RELEASE_NOTES.md](RELEASE_NOTES.md) for the historical release summary and
[ROADMAP.md](ROADMAP.md) for the remaining validation work.

| Target | Status in 1.0.0 |
|---|---|
| Linux x86_64 (Wayland) | **Runtime-verified.** 134 tests, 10 ignored GPU/Wayland/tray tests, 22 doctests, Clippy and Rustdoc passed. A nested KWin 6.8.3 session validated windows, layer surfaces, the scene backdrop pass, Liquid Glass pixels, an inherited `WAYLAND_SOCKET`, keyboard input and shader reload. |
| Linux x86_64 (X11) | Built and unit-tested through the shared GPUI-CE Linux backend. Live validation targeted Wayland; a dedicated X11 runtime pass was not part of this release. |
| FreeBSD | The Linux/FreeBSD WGPU backend and the scene hooks compile from the shared sources. **Runtime not verified** because no FreeBSD host was available. |
| Windows x86_64 | The library and examples type-check with `x86_64-pc-windows-gnu`. The MSVC DXBC workflow is provided, but a native MSVC build and the Windows runtime were **not verified** for this release. Windows Direct3D does not expose the Linux/FreeBSD scene hook. |
| Android aarch64 | The library, `android-host` feature and examples type-check with `aarch64-linux-android`. The signed NativeActivity APK workflow is provided, but APK execution on a device or emulator was **not verified** for this release. |

“Runtime not verified” means the code is present and compile-checked where
noted, but the release was not exercised on that host. Treat those targets as
supported in source with post-1.0 validation pending.

## API

- `run` and `LaunchOptions` initialize GPUI, the theme, and a desktop window.
  For a custom lifecycle, use `application().run(...)` with `initialize`.
  `open_window` accepts `LaunchOptions`; `open_window_with` accepts native
  `WindowOptions`. Both return GPUI's `Result` with the window and view handles.
  On Android, use `app::android_host` with the `android-host` feature to
  embed GPUI in an Activity, or supply a backend using
  `Application::with_platform` before calling `initialize`.
- `widgets` exposes Kit controls, menus, dialogs, inputs, lists, tables,
  navigation, charts, and layouts. Configure the widget with its builders
  and compose it with fluent GPUI elements.
- `glide_ui::gpui` re-exports GPUI Kit, including its `component` and `base`
  namespaces. Use its controls, editor, dock serialization and lower-level
  GPUI functionality directly.
- `Workspace`, `tabs` and `ContentPanel` simplify dock integration.
- `theme` provides light/dark switching and `Theme::update`-based custom colors.
- `Glass` creates a rounded translucent surface using GPUI's backdrop
  filter. `animation` exposes entry effects and Kit motion primitives.
  Use `animation::Timeline` to scrub or reverse one or more keyframe tracks,
  or `animation::bake_keyframes` to precompute samples. `AnimationClip` loads
  editable JSON tracks that can share a playhead. Use `MotionGesture` to
  transfer drag velocity into `Inertia`, and `FrameClock` to drive playback
  from GPUI render frames.
- On Linux, `desktop::wayland` prepares Layer Shell options for panels,
  wallpapers, docks, launchers and overlays. `layer_shell_version` queries
  the compositor without creating a surface. Use `open_layer_window` to
  open a raw GPUI surface with a protocol-version check and its own alpha.
  `desktop::wayland::workspaces` discovers and controls workspaces where the
  compositor advertises `ext-workspace-v1`.
  `desktop::global_shortcuts` binds user-configurable shortcuts through
  XDG Desktop Portal on Linux. `desktop::tray` registers a tray host with
  the running StatusNotifierWatcher service and exposes item updates,
  metadata, icons, and actions.

The default features are `component` and `assets`; the latter preserves the
0.1 icon catalog. Use `default-features = false` for the base-only layer.
Enable only `component` to keep widgets and use geometric control marks for
core controls. Use `widgets::widget_assets` in a custom application or
supply your own asset source.
`tree-sitter` enables the Kit's optional language grammars and `test-support`
enables upstream test APIs. Theme mode follows the system only at startup;
call `theme::sync_system` to apply a later appearance change. Without
`component`, theme options are inert.

### Effects and limitations

Backdrop blur samples previously drawn content **inside the window**, not
arbitrary windows behind it. A transparent Linux window requests compositor
blur, which depends on the compositor. Set `Glass::blur(px(0.))` for a
translucent fallback. For an offscreen texture, `effects::LiquidGlass` adds
edge refraction, blur, tint, and directional rim lighting. The size-based
`grow_in` animation affects layout.

`shaders::ShaderSource` validates WGSL on the CPU and exposes diagnostics,
entry points, resource bindings, and pipeline constants. Call
`shaders::ShaderFile::reload` after a save or a watcher notification to update
the source while retaining the last valid version on failure. On native
platforms, `file_watch::FileWatch` delivers file changes for shader and
animation reload. `shaders::preview::PreviewRenderer` compiles fragment shaders,
binds wgpu resources, and composes passes offscreen. Use `PreviewProgram` to
retain a drawable pipeline when an edit fails. On Linux and FreeBSD,
`WindowPreview` presents the result in a GPUI element without CPU readback.
On other native backends, capture the final target as a GPUI image.
On Linux and FreeBSD, `glide_ui::application` and `glide_ui::run` select
Glide's WGPU backend. Use `effects::SceneLiquidGlass` in a GPUI canvas
paint callback to draw a lens over earlier content in the same layer, or use
`effects::paint_scene_backdrop` for a custom shader pass. No additional
Cargo configuration is required. The upstream `glide_ui::gpui::application`
remains available for applications that use the upstream platform directly;
scene backdrop passes return an error on those windows. See
[validation/README.md](validation/README.md) for the renderer build and the
real-window validation fixture.

On Glide windows, `Window::gpu_context()` still supplies the shared WGPU
device and queue, which `PreviewRenderer::from_window` uses. Applications
that downcast `Window::gpu_context_info()` to the upstream renderer's
concrete handle type should use the upstream application constructor.

### Release binary size

Glide does not initialize the shader or animation helpers unless you call
them. The default release linker drops unreferenced helper code. When shipping
an application, set `strip = "symbols"` in its `[profile.release]` if you do
not need symbols in the distributed executable.

### API compatibility

To migrate from GPUI-DE, change the dependency to `glide-ui` and
imports from `gpui_de` to `glide_ui`. The existing `gpui`, `base`, and `prelude` paths and the default
`component` and `assets` features remain supported.
The 1.0 compatibility policy covers public Glide APIs, documented default
behavior, and re-exported upstream types. Upstream changes that break those
APIs require a Glide major release. See [ROADMAP.md](ROADMAP.md) for the
remaining post-1.0 validation and upstream work.

### Android Activity integration

[`examples/android_host.rs`](examples/android_host.rs) registers a Kit
window for each hosted surface and initializes the SDK on GPUI's render
thread. Compile it with:

```sh
cargo check --target aarch64-linux-android --features android-host --example android_host
```

In an Android app, compile the Rust UI into your native library and call
its startup from the JNI bridge after registering the Activity. Forward
surface creation, resize, and destruction, Activity lifecycle, touch, keyboard,
and IME events through `app::android_host`; its Rustdoc gives the callback
order and threading requirements. A runnable APK also needs the Android
SDK/NDK, a Java host, and the JNI bindings.

The [native validation workflows](validation/README.md) also include an
independent, signed Android NativeActivity smoke-test APK and a Windows
MSVC build that checks the generated Direct3D shader objects.

## License and attribution

Apache-2.0; see [LICENSE-APACHE](LICENSE-APACHE) and [NOTICE](NOTICE). Glide
depends on the Apache-2.0 GPUI-CE and GPUI-CE Kit ecosystem. Their upstream
licenses and bundled asset licenses apply to those dependencies.
