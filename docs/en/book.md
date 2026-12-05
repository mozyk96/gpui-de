# The Glide Book

## 1. Build your first window

Use Rust 1.95 or newer. In a Cargo project, add `glide-ui` at version `1.0.0`. On Linux, install your distribution's Wayland, X11, fontconfig, and graphics development packages.

Save this program as `src/main.rs` and run `cargo run` from a desktop session. Select **Add one**. The text starts at `0` and changes to `1`. Select the button again using Tab and Space.

```rust,no_run
use glide_ui::{LaunchOptions, gld::{Document, Value, View}, prelude::*};

fn main() -> Result<(), glide_ui::gld::Diagnostic> {
    let document = Document::parse(r#"
        Column { padding: 20; gap: 8
            Text { text: $count }
            Button { text: "Add one"; on-click: "increment" }
        }
    "#)?;
    let view = View::new(document).with_state("count", 0.)
        .on("increment", |_, state, _, _| {
            if let Value::Number(count) = state["count"] {
                state.insert("count".into(), (count + 1.).into());
            }
        });
    # #[cfg(not(any(target_os = "android", target_os = "ios")))]
    glide_ui::run(LaunchOptions::new("Counter"), |_, app| app.new(|_| view));
    Ok(())
}
```

Exercise: change the increment to `2.` and the button text to `"Add two"`. If the view reports an unknown action, check that the string in `on-click` matches `View::on`.

## 2. Bind controls and use a breakpoint

Put editable application data in Rust state. In the Gallery, `Input { text: "Project name"; bind: "name" }` reads and writes the `name` entry, updating dependent elements. `Input`, `Checkbox`, and `Slider` accept `bind`. An optional `on-change` handler sees state after the write. To handle changes yourself, use `value: $name` with `on-change`. Omit both `value` and `bind` for an input that retains its own draft while mounted.

Resize the Gallery below 620 logical pixels. The `if $viewport.width < 620` branch changes the caption. `Row` wraps and `Column` stacks children. Use `Scroll` with a constrained height or `full: true` when content can grow beyond the window. Exercise: add an `else` branch to a checkbox-controlled section.

## 3. Reuse parts and work on files

Place shared components, styles, and themes in another `.gld` file and import it by relative path. Keep one root in the entry document. Use `View::load` for disk UI and `Document::embedded` with `include_str!` for distribution. Embedded documents do not need the source files or a watcher at runtime; they are parsed when loaded.

Run `cargo run --example glide_gallery -- --watch` from the repository. Edit a label in `examples/gallery/components.gld`, save, and see it change without resetting the slider. To check error recovery, omit a closing brace, save, then fix it. The terminal reports the invalid save; the previous view remains visible. Use `cargo run --release --example glide_gallery` to exercise the embedded path.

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
| Condition | `if $ready { Text { text: "Ready" } } else { Text { text: "Waiting" } }`. `else` is optional; only the chosen branch is evaluated. |
| List | `for row in $rows key $row.id { Text { text: $row.title } }`. Keys must be unique text or finite numbers within the loop. Use a persistent data ID when rows can reorder. |
| Import | `import "parts.gld"`. Imported files declare components, styles, or themes. Import cycles and duplicate definitions produce diagnostics. |
| Component | `component Heading { prop title: "Untitled"; Text { text: $title } }`. Use `Heading { title: "Settings" }` and declare a default for each property. Use a Rust factory when you need custom child content or native behavior. |
| Style | `style body { padding: 12 }` and `Panel { style: "body" }`. Explicit properties override style defaults. |
| Theme | `theme Night { text: "#eeeeee" }`. Select it with `with_theme("Night")` and read `$theme.text`. |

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

Set `opacity` between `0` and `1`. With `spring-opacity: true`, changes to that property use the native theme's control spring. Containers accept `on-pinch` and send the platform's incremental scale change as a number. Provide a button for devices without pinch events, as the Gallery does for glass opacity.

For dialogs, notifications, dock layouts, interactive data tables, and virtual lists, use the corresponding `widgets` modules in Rust. `effects::SceneLiquidGlass` samples and refracts the current scene on Linux and FreeBSD; `effects::LiquidGlass` runs the same material over an offscreen texture. `shaders` exposes WGSL validation and preview. Use `animation` for timelines, springs, and motion gestures. Canvas draws using the same GPUI window as the other elements.

### Choosing a renderer

`renderer::RendererConfig` selects the graphics backend and adapter before the first window opens. Pass it to `LaunchOptions::renderer` or call `renderer::select` during custom startup. The builders accept a backend (`vulkan`, `opengl`, `directx12`, `metal`, `webgpu`, or `auto`) and a `Gpu` preference (`HighPerformance`, `LowPower`, `Name`, `AdapterId`, or `Auto`). `renderer::available()` lists the backends and adapters this process can actually use, and `RendererInfo::for_window` reports the active backend, GPU name and kind, device and vendor IDs, and driver. An unsupported request fails with the requested values and the candidates that were found; Glide never substitutes a different API silently. On Linux and FreeBSD the vendored WGPU backend honours Vulkan and OpenGL requests; DirectX 12, Metal, and WebGPU report an explicit unsupported-platform error.

### Liquid Glass and custom effects

The scene lens blurs the already painted window content with a separable Gaussian kernel, then bends it through a rounded bevel. Zero `blur` skips both blur passes; zero `refraction` removes the base bend. `edge-width` sets how far the bevel extends inward, `thickness` scales the bend and rim shading, and `dispersion` splits colors at the edge. Move the key light with `light-x` and `light-y`, or update `LiquidGlassStyle::light` each frame in Rust.

Choose `regular` for a softly tinted pane, `clear` to reveal detail, `frosted` to soften it, `thick` for stronger optics, `smoked` for a dark surface, or `readable` for dark text on a light surface. `LiquidGlassStyle::default()` is `regular`. Rust tint values are linear RGBA; `.gld` `background` takes an sRGB color and replaces the preset tint. Tint alpha controls the strength of the tint; `.gld` `opacity` fades the whole element, including the glass and its children.

On Linux and FreeBSD, `Glass::build_liquid()` uses the scene lens. Other targets use the `Glass::build()` backdrop-filter fallback without the optical parameters. `.gld` distances are logical pixels; `LiquidGlassStyle` distances are device pixels. The material samples content inside the current window.

Run `cargo run --release --example glide_gallery -- --renderer vulkan` or substitute `opengl` to compare materials on the same moving grid. Selecting a preset resets blur and refraction to its defaults. The shader comparison shows the original backdrop, `aurora.wgsl`, and the result of applying `focus.wgsl` after Aurora. Move the pointer over the last panel to change its focus.

A custom effect is a WGSL module that samples the backdrop and writes over it. Declare the bindings from `effects::EFFECT_PRELUDE` (texture 0, sampler 1, and a uniform buffer 2 with resolution, time, bounds, pointer, and eight parameters), then append a fragment entry point:

```wgsl
@fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let color = textureSample(backdrop, backdrop_sampler, uv);
    return vec4<f32>(color.rgb * (1.0 + effect.params_a.x), color.a);
}
```

Load it with `effects::SceneEffect::open`, or validate an inline string with `SceneEffect::new`. `with_entry` selects another fragment entry point and `with_padding` copies more of the surrounding scene for effects that sample beyond their bounds. Paint it with `SceneEffect::paint(window, bounds, input)`, where `input` supplies time, a pointer in logical pixels, and eight parameters. Painting several effects in order composes them because each pass samples the previous result. Pipelines are cached per device and target format.

For shared WGSL code, use `SceneEffect::open_with_imports`. The paths are relative to the main file; the files are prepended in order. Use `with_resources` to bind extra textures, samplers or buffers in group 1 on the window's device. In `.gld`, register the effect with `View::effect("aurora", effect)`, then use `Panel { effect: "aurora"; effect-params: "0.45" }`. A comma-separated list runs each named effect with the same parameters in order.

For Hot Reload, clone the active `SceneEffect`, call `reload()` when `file_watch::FileWatch` reports a change to the main file or an import, and call `prepare(window)` to check the candidate against the window's GPU before swapping it in with `View::set_effect`. Keep the original when either check fails. The Gallery watches `examples/gallery/aurora.wgsl`; use `GLIDE_GALLERY_SHADER` to watch a different file.


## 7. Cookbook, platform support, and migration

- **Choose a GPU.** Build a `renderer::RendererConfig`, pass it to `LaunchOptions::renderer`, and inspect `renderer::available()` when you need a list of adapters. Persist the user's choice with `renderer::save` and `renderer::load`, then restart the process so the new device is created once.
- **Add a custom effect.** Save a WGSL module that follows `effects::EFFECT_PRELUDE`, load it with `SceneEffect::open`, and paint it in a canvas above the content it should sample. Watch the file and call `reload()` to update without restarting.
- **Tune Liquid Glass.** Start from a preset such as `LiquidGlassStyle::frosted()` and override `refraction`, `blur`, `thickness`, or `dispersion`. Apply `.scaled(window.scale_factor())` when values are authored in logical pixels.
- **Add a dialog.** Register a button action, call `widgets::WindowExt::open_dialog` from the handler, and return a dialog with a title and content. The Gallery has a runnable example.
- **Inspect a shader.** Run `cargo run --example shader_preview -- examples/gradient.wgsl > gradient.ppm`. Open the PPM to see the first frame. If compilation fails, use the emitted WGSL source diagnostic.
- **Add an extra window.** Use `open_window` with a fresh `View` and `LaunchOptions`. Share application state using a Rust entity when both windows need to edit the same model.
- **Troubleshoot reload.** Check the filename and imports in a diagnostic. A candidate is evaluated at the current viewport; test alternate branches by resizing and changing state.
- **Migrate from GPUI-DE.** Change `gpui-de` in Cargo to `glide-ui` and Rust imports from `gpui_de` to `glide_ui`. The native API remains available; migrate one view at a time.

Desktop uses the existing GPUI backend. Linux and FreeBSD have the vendored WGPU scene extensions; Windows and macOS use their upstream native backends. Android uses the Activity bridge with the `android-host` feature. Inspect the release verification record for tested targets. iOS and WebAssembly have no verified Glide application host. iOS needs a supported window and lifecycle integration; the Web needs an event loop, text/IME and accessibility adapters, and renderer integration for browser surfaces.

## 8. Architecture and Rust API

`Document` parses and loads a source graph. `Document::resolve` evaluates it with a `State`, `Viewport`, and optional named theme. The `Resolved` tree is independent of a window. `View` validates built-in properties, renders using GPUI, and invalidates the entity after an action. Its retained native inputs and sliders use tree identity; `View::replace_document` validates before replacing a running document.

Read the Rust API entries in the generated rustdoc for `gld`, `app`, `renderer`, `widgets`, `effects`, `animation`, `shaders`, and `desktop`. `renderer` owns backend and adapter selection; `effects` owns the Liquid Glass material and custom scene passes. For a complete working application, read `examples/glide_gallery.rs` and the two `.gld` files in `examples/gallery`.
