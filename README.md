# GPUI Developer Edition

GPUI-DE is a small Rust toolkit for native desktop applications. It builds
on GPUI Community Edition and its compatible GPUI Kit, retaining access to
their full APIs while providing straightforward startup, dock and glass
helpers.

## Installation

```toml
[dependencies]
gpui-de = "0.1"
```

For this checkout, use `gpui-de = { path = "../gpui-de" }` instead. Rust 1.95
or newer is required. Linux builds require the usual Wayland/X11, fontconfig
and graphics development libraries.

```rust,no_run
use gpui_de::prelude::*;

struct Hello;
impl Render for Hello {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().items_center().justify_center()
            .child("Hello from GPUI-DE")
    }
}
fn main() {
    gpui_de::run(LaunchOptions::new("Hello").dark(), |_, cx| cx.new(|_| Hello));
}
```

Run the examples from the repository:

```sh
cargo run --example minimal
```

## API

- `run` and `LaunchOptions` initialize GPUI, the theme, and a desktop window.
  For a custom lifecycle, use `application().run(...)` with `initialize`.
  `open_window` accepts `LaunchOptions`; `open_window_with` accepts native
  `WindowOptions`. Both return GPUI's `Result` with the window and view handles.
  Android hosts supply their own GPUI backend with
  `Application::with_platform` before calling `initialize`.
- `widgets` exposes Kit controls, menus, dialogs, inputs, lists, tables,
  navigation, charts, and layouts. Configure the widget with its builders
  and compose it with fluent GPUI elements.
- `gpui_de::gpui` re-exports GPUI Kit, including its `component` and `base`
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
  wallpapers, docks, launchers and overlays. Check the Wayland backend
  with `is_wayland`; the compositor must also advertise Layer Shell.
  Open through `App::open_window` for surfaces that paint their own alpha.
  `desktop::wayland::workspaces` discovers and controls workspaces where the
  compositor advertises `ext-workspace-v1`.
  `desktop::global_shortcuts` binds user-configurable shortcuts through
  XDG Desktop Portal on Linux. `desktop::tray` registers a tray host with
  the running StatusNotifierWatcher service and exposes item updates,
  metadata, icons, and actions.

The default `component` feature enables widgets. Use
`default-features = false` for the base-only layer. Default applications
register geometric control marks, such as checkbox ticks and disclosure
arrows. Use `widgets::widget_assets` in a custom application or supply your
own assets. Enable `features = ["assets"]` to use the 0.1 icon source.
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
Inline scene effects that sample GPUI's own backdrop still require renderer
integration.

### Release binary size

GPUI-DE does not initialize the shader or animation helpers unless you call
them. The default release linker drops unreferenced helper code. When shipping
an application, set `strip = "symbols"` in its `[profile.release]` if you do
not need symbols in the distributed executable.

### API compatibility

GPUI-DE is preparing its 1.0 API. The existing `gpui`, `base`, and `prelude`
paths remain supported alongside the SDK modules. After 1.0, public API and
re-exported types follow Rust semver; upstream upgrades that break existing
callers require a GPUI-DE major release.

## License and attribution

Apache-2.0; see [LICENSE-APACHE](LICENSE-APACHE) and [NOTICE](NOTICE). GPUI-DE
depends on the Apache-2.0 GPUI-CE and GPUI-CE Kit ecosystem. Their upstream
licenses and bundled asset licenses apply to those dependencies.
