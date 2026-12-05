# The Glide Book

## 1. Build your first window

Use Rust 1.95 or newer. In a Cargo project, add `glide-ui` at version `1.0.0`. On Linux, install your distribution's Wayland, X11, fontconfig, and graphics development packages.

Save this program as `src/main.rs` and run `cargo run` from a desktop session. Select **Add one**. The text starts at `0` and changes to `1`. Select the button again using Tab and Space.

```rust,no_run
use glide_ui::{app, gld::{Document, StateAccess}};

# #[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() -> glide_ui::gpui::Result<()> {
    let document = Document::parse(r#"
        Column { padding: 20; gap: 8
            Text { text: $count }
            Button { text: "Add one"; on-click: "increment" }
        }
    "#)?;
    app("Counter").document(document).size(720., 480.)
        .state("count", 0.)
        .on("increment", |state| {
            state.set("count", state.number("count").unwrap_or_default() + 1.);
        })
        .run()
}
# #[cfg(any(target_os = "android", target_os = "ios"))] fn main() {}
```

Exercise: change the increment to `2.` and the button text to `"Add two"`. If the view reports an unknown action, check that the string in `on-click` matches `.on`. Use `.on_value` if the handler needs an event payload; `Action::text`, `Action::number`, and `Action::boolean` read it without matching on `Value`.

## 2. Bind controls and use a breakpoint

Put editable application data in Rust state. `Input { text: "Project name"; bind: "name" }` reads and writes the `name` entry, updating dependent elements. `Input`, `Checkbox`, and `Slider` accept `bind`. An optional `on-change` handler sees state after the write. To handle changes yourself, use `value: $name` with `on-change`. Omit both `value` and `bind` for an input that retains its own draft while mounted.

Use `if $viewport.width < 620` to change the layout below 620 logical pixels. `Row` wraps and `Column` stacks children. Use `Scroll` with a constrained height or `full: true` when content can grow beyond the window. Exercise: add an `else` branch to a checkbox-controlled section.

## 3. Reuse parts and work on files

Place shared components, styles, and themes in another `.gld` file and import it by relative path. Keep one root in the entry document. Use `app("My App").load("ui/main.gld")` for disk UI and pass `Document::embedded` with `include_str!` to `.document(...)` for distribution. Embedded documents are parsed at startup and need no external source files.

Run `cargo run --example minimal -- --watch` from the repository. Increment the counter, then edit a label in `examples/counter.gld`: the count stays. To check recovery, omit a closing brace, save, then fix it. The terminal reports the invalid save and keeps the previous view. Run without `--watch` to use the embedded UI.

You can also test bindings without opening a window. This example loads an imported component and verifies the resulting tree:

```rust
use glide_ui::gld::{Document, State, Value, Viewport};

let document = Document::embedded("app.gld", &[
    ("app.gld", r#"
        import "parts.gld"
        Column {
            for name in $names key $name { Greeting { title: $name } }
        }
    "#),
    ("parts.gld", r#"
        component Greeting {
            prop title: "Guest"
            Text { text: $title }
        }
    "#),
])?;
let state = State::from([("names".into(), Value::List(vec!["Ada".into(), "Grace".into()]))]);
let root = document.resolve(&state, Viewport::new(640., 480.), None)?;
assert_eq!(root.children().len(), 2);
assert_eq!(root.children()[1].properties()["text"], Value::from("Grace"));
# Ok::<(), glide_ui::gld::Diagnostic>(())
```

Exercise: pass a second `"Ada"` and verify the duplicate key diagnostic. If names can repeat in your data, use records with a separate stable ID.

## 4. Extend the native view

Use `View::component` to render a resolved element with Rust. The factory gets properties, rendered children, and the GPUI window and view context. It can return a styled control, canvas, or custom element. Use `View::dispatch` to send named actions from a factory; handle its error when an action isn't registered.

Use `application`, `initialize`, and `open_window_with` for custom startup and multiple windows. Use `desktop::wayland::open_layer_window` on a compositor with the necessary Layer Shell protocol for docks, panels, wallpapers, and overlays. To keep an app entirely in Rust, implement `Render` and use the `prelude` and `widgets` modules.

## 5. `.gld` reference

| Construct | Syntax and meaning |
|---|---|
| Element | `Column { Text { text: "Hello" } }`. Names are case-sensitive; properties use `name: expression` and optional `;`. |
| Names and comments | Names begin with an ASCII letter or `_`; subsequent characters can include digits and `-`. `//` starts a line comment outside strings. |
| Values | Double-quoted JSON strings, finite decimal numbers (including exponent notation), `true`, `false`, or bindings. Rust also supplies lists and records. |
| Binding | `$name` reads a value; `$row.title` traverses record fields. `$viewport.width` and `$viewport.height` use logical pixels. `<` compares two numbers and yields a boolean. |
| Condition | `if $ready { Text { text: "Ready" } } else { Text { text: "Waiting" } }`. Use `else { if ... { ... } }` for a second condition; there is no `else if` syntax. Only the chosen branch is evaluated. |
| List | `for row in $rows key $row.id { Text { text: $row.title } }`. Keys must be unique text or finite numbers within the loop. Use a persistent data ID when rows can reorder. |
| Import | `import "parts.gld"`. Imported files declare components, styles, or themes. Import cycles and duplicate definitions produce diagnostics. |
| Component | `component Heading { prop title: "Untitled"; Text { text: $title } }`. Use `Heading { title: "Settings" }` and declare a default for each property. Use a Rust factory when you need custom child content or native behavior. |
| Style | `style body { padding: 12 }` and `Panel { style: "body" }`. Explicit properties override style defaults. |
| Theme | `theme Night { text: "#eeeeee" }`. Select it with `.theme("Night")` on the app and read `$theme.text`. |

## 6. Component and effect catalog

<svg viewBox="0 0 460 88" width="460" role="img" aria-label="Input, progress and glass control examples">
<rect width="460" height="88" rx="12" fill="#182333"/><rect x="20" y="24" width="125" height="40" rx="8" fill="#304563"/>
<rect x="168" y="37" width="124" height="14" rx="7" fill="#3f5672"/><rect x="168" y="37" width="62" height="14" rx="7" fill="#9bd7ff"/>
<circle cx="354" cy="39" r="25" fill="#a77ae5"/><rect x="337" y="22" width="97" height="44" rx="14" fill="#92d8dd" fill-opacity=".6"/>
</svg>

| Element | Specific properties |
|---|---|
| `Row`, `Column`, `Panel`, `List`, `Scroll` | `gap`; containers accept children. `.gld` lists render their rows eagerly; use the native virtual list for large collections. |
| `Text` | `text` (text, number, or boolean), `font-size` |
| `Button` | `text`, `disabled`, `on-click`, optional action `value` |
| `Checkbox` | `text`, `disabled`, `checked`, `on-change` emits a boolean |
| `Input` | `text` supplies the accessible name, `placeholder`, `disabled`, `value`, `on-change` emits text. Add a visible `Text` label. |
| `Slider` | `disabled`, `value` from 0 to 100, `on-change` emits a number |
| `Progress` | Required `value` from 0 to 100 |
| `Tabs` | `items` (list of text labels), `selected` (zero-based index), `on-change` emits the index. Use it with `if` to show the selected section. |
| `Menu` | `text`, `items` (list of text labels), `disabled`; `on-change` emits a zero-based index |
| `Table` | `text` names the table for assistive technology; `columns` is a list of headings; `rows` is a list of lists with one text, number, or boolean per column |
| `Separator` | Horizontal rule |
| `Spacer` | Use `width`, `height`, or `grow` |
| `Glass` | Liquid Glass material: `glass` preset (`regular`, `clear`, `frosted`, `thick`, `smoked`, `readable`), `blur`, `radius`, `refraction`, `highlight`, `thickness`, `edge-width`, `dispersion`, `saturation`, `specular`, `inner-shadow`, `frost`, `contrast`, `brightness`, `adaptive`, `light-x`, `light-y`, and a `background` tint; accepts children |
| Any container | `effect` names one or more registered WGSL effects and `effect-params` supplies up to eight comma-separated floats; children paint above the effect |

All built-ins accept `padding`, `width`, `height`, `radius`, `full`, `grow`, `shadow`, `background`, and `color`. Lengths are logical pixels. Colors use `#RRGGBB` or `#RRGGBBAA`. For a two-stop gradient, set `background`, `gradient-end`, and optionally `gradient-angle` (degrees, default `90`) on a non-`Glass` element.

Use `fade-in-ms: 180` for an entry transition. Set it to `0` or bind it to a Rust preference that supplies `0` when reduced motion is enabled.

Set `opacity` between `0` and `1`. With `spring-opacity: true`, changes to that property use the native theme's control spring. Containers accept `on-pinch` and send the platform's incremental scale change as a number. Provide a button for devices without pinch events.

For dialogs, notifications, dock layouts, interactive data tables, and virtual lists, use the corresponding `widgets` modules in Rust. `effects::SceneLiquidGlass` samples and refracts the current scene on Linux and FreeBSD; `effects::LiquidGlass` runs the same material over an offscreen texture. `shaders` exposes WGSL validation and preview. Use `animation` for timelines, springs, and motion gestures. Canvas draws using the same GPUI window as the other elements.

### Choosing a renderer

Use `.renderer(Backend::Vulkan).gpu(Gpu::LowPower)` before `.run()`, or pass `RendererConfig` to `LaunchOptions::renderer` for native startup. `renderer::available()` probes adapters without a window; `RendererInfo::for_window` reports the active backend, adapter, IDs, and driver for a Glide WGPU window. Linux and FreeBSD honor Vulkan, OpenGL, and explicit GPU selection. Windows uses the upstream D3D11 window backend, so a DX12 request returns an unsupported-backend error; **native Windows runtime testing has not been performed**. Explicit Metal and WebGPU selection is deferred.

### Liquid Glass and custom effects

The scene lens blurs the already painted window content with a separable Gaussian kernel, then bends it through a rounded bevel. Zero `blur` skips both blur passes; zero `refraction` removes the base bend. `edge-width` sets how far the bevel extends inward, `thickness` scales the bend and rim shading, and `dispersion` splits colors at the edge. Move the key light with `light-x` and `light-y`, or update `LiquidGlassStyle::light` each frame in Rust.

Choose `regular` for a softly tinted pane, `clear` to reveal detail, `frosted` to soften it, `thick` for stronger optics, `smoked` for a dark surface, or `readable` for dark text on a light surface. `LiquidGlassStyle::default()` is `regular`. Rust tint values are linear RGBA; `.gld` `background` takes an sRGB color and replaces the preset tint. Tint alpha controls the strength of the tint; `.gld` `opacity` fades the whole element, including the glass and its children.

On Linux and FreeBSD, `Glass::build_liquid()` uses the scene lens. Other targets use the `Glass::build()` backdrop-filter fallback without the optical parameters. `.gld` distances are logical pixels; `LiquidGlassStyle` distances are device pixels. The material samples content inside the current window.

Run `GLIDE_RENDERER=vulkan cargo run --example materials` or use `opengl`. The example shows frosted glass, the original backdrop, `aurora.wgsl`, and `focus.wgsl` applied after Aurora. Move the pointer over the last panel to change its focus when the window redraws.

A custom effect is a WGSL module that samples the backdrop and writes over it. Declare the bindings from `effects::EFFECT_PRELUDE` (texture 0, sampler 1, and a uniform buffer 2 with resolution, time, bounds, pointer, and eight parameters), then append a fragment entry point:

```wgsl
@fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let color = textureSample(backdrop, backdrop_sampler, uv);
    return vec4<f32>(color.rgb * (1.0 + effect.params_a.x), color.a);
}
```

Load it with `effects::SceneEffect::open`, or validate an inline string with `SceneEffect::new`. `with_entry` selects another fragment entry point and `with_padding` copies more of the surrounding scene for effects that sample beyond their bounds. Paint it with `SceneEffect::paint(window, bounds, input)`, where `input` supplies time, a pointer in logical pixels, and eight parameters. Painting several effects in order composes them because each pass samples the previous result. Pipelines are cached per device and target format.

For shared WGSL code, use `SceneEffect::open_with_imports`. Paths are relative to the main file and contents are prepended in order. Use `with_resources` for group 1 bindings on the window's device. Register `.effect("aurora", effect)` on the app, then use `Panel { effect: "aurora"; effect-params: "0.45" }`. A comma-separated list runs effects in order with the same parameters. On other targets, guard `effect:` with `if $scene-effects` and set the binding from Rust; an evaluated `effect:` there produces a platform diagnostic.

For shader Hot Reload, watch the main file and its imports with `file_watch::FileWatch`. In a native window update, call `reload_for_window(window)` and install the updated effect with `View::set_effect` only on success. `reload()` also validates against previously compiled live device/format pairs. A failed candidate preserves the working effect.


## 7. Cookbook, platform support, and migration

- **Choose a GPU.** Build a `renderer::RendererConfig`, pass it to `LaunchOptions::renderer`, and inspect `renderer::available()` when you need a list of adapters. Persist the user's choice with `renderer::save` and `renderer::load`, then restart the process so the new device is created once.
- **Add a custom effect.** Save a WGSL module that follows `effects::EFFECT_PRELUDE`, load it with `SceneEffect::open`, and paint it in a canvas above the content it should sample. Watch the file and call `reload()` to update without restarting.
- **Tune Liquid Glass.** Start from a preset such as `LiquidGlassStyle::frosted()` and override `refraction`, `blur`, `thickness`, or `dispersion`. Apply `.scaled(window.scale_factor())` when values are authored in logical pixels.
- **Add a dialog.** Use `View::on` when an action needs the window and call `widgets::WindowExt::open_dialog` from that handler.
- **Inspect a shader.** Run `cargo run --example shader_preview -- examples/gradient.wgsl > gradient.ppm`. Open the PPM to see the first frame. If compilation fails, use the emitted WGSL source diagnostic.
- **Add an extra window.** Use `open_window` with a fresh `View` and `LaunchOptions`. Share application state using a Rust entity when both windows need to edit the same model.
- **Troubleshoot reload.** Check the filename and imports in a diagnostic. A candidate is evaluated at the current viewport; test alternate branches by resizing and changing state.

Desktop uses the existing GPUI backend. Linux and FreeBSD have the vendored WGPU scene extensions; Windows and macOS use their upstream native backends. Android uses the Activity bridge with the `android-host` feature. Inspect the release verification record for tested targets. iOS and WebAssembly have no verified Glide application host. iOS needs a supported window and lifecycle integration; the Web needs an event loop, text/IME and accessibility adapters, and renderer integration for browser surfaces.

## 8. Architecture and Rust API

`Document` parses and loads a source graph. `Document::resolve` evaluates it with a `State`, `Viewport`, and optional named theme. The `Resolved` tree is independent of a window. `View` validates built-in properties, renders using GPUI, and invalidates the entity after an action. Its retained native inputs and sliders use tree identity; `View::replace_document` validates before replacing a running document.

See `gld`, `app`, `renderer`, `widgets`, `effects`, `animation`, `shaders`, and `desktop` in rustdoc. `examples/minimal.rs` and `examples/materials.rs` are runnable applications. The library and CLI deny unsafe code in their own implementation; the vendored Linux and WGPU modules are explicit exemptions for platform code and FFI. The Android NativeActivity example and template use the unsafe linkage attribute to export the host entry point. External dependencies have their own policies.

## 9. Command line and templates

Install with `cargo install --path glide-cli --locked` from the checkout. `glide new hello --glide-path "$PWD"` uses the local Glide source; omit `--glide-path` when `glide-ui` is available in your Cargo registry. `glide init [PATH]` adds the dependency and a starter `ui/main.gld` if absent, retaining existing Rust and `.gld` files.

Use `--template minimal` for a greeting, `desktop` for a styled counter and a bound input, or `mobile` for a responsive desktop preview and Android NativeActivity `cdylib`. The mobile template does not create an APK; use an Android NDK and Activity project. Type-check its native library with `glide check --lib --target aarch64-linux-android`; use `build` in place of `check` to link it with the NDK.

`glide run` uses Cargo and watches disk UI by default. `--no-reload` disables watching. Choose `--renderer vulkan` or `--renderer opengl` and `--gpu high`, `--gpu low`, `--gpu name:Radeon`, or `--gpu id:0x1638`. The options override `UiApp` settings for this run. The templates load disk UI in debug mode and embed it in release mode. Use `--target` to pass a Cargo target and `--bin` to select a binary.

`glide build` validates `.gld` and builds in release mode. `glide check` validates syntax and imports, then calls Cargo; app-provided bindings and actions are checked when the app starts or redraws. `glide fmt` formats `.gld` and Rust; `--check` reports changes without writing. `glide doctor` reports tools, Linux system dependencies, display environment, and available WGPU adapters without testing presentation.
