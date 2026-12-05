# Glide

Glide builds native Rust interfaces from `.gld` layouts, Rust state, and Rust
event handlers. It also exposes the native GPUI Community Edition and GPUI Kit
APIs for custom widgets and platform integration.

[English Book](docs/en/book.md) · [Українська](docs/uk/book.md) ·
[Русский](docs/ru/book.md) · [Rust API](https://docs.rs/glide-ui)

## Quick start

Use Rust 1.95 or newer. On Linux, install your distribution's Wayland/X11,
fontconfig, and graphics development packages; `glide doctor` checks the
local environment. To try the release candidate from this checkout:

```sh
cargo install --path glide-cli --locked
glide new hello --glide-path "$PWD"
cd hello
glide run
```

`--glide-path` uses a local checkout in place of the registry. In apps using
the registry, add `glide-ui = "1.0"` to `[dependencies]`.

```rust,no_run
fn main() -> glide_ui::gpui::Result<()> {
    glide_ui::app("Hello").load("ui/main.gld").run()
}
```

```gld
Column {
    full: true
    padding: 24
    Text { text: "Hello from Glide" }
}
```

Use `.state("name", value)` for initial values and `.on("action", |state| ...)`
for callbacks. `gld::StateAccess` gives typed getters and `set`. Inputs,
checkboxes, and sliders can write back directly with `bind`. `.size`,
`.renderer`, and `.gpu` configure startup. Use `Document::embedded` to ship UI
and its imports with the executable, or `UiApp::into_view` to use the same
bindings in a native GPUI host.

## CLI

| Command | What it does |
|---|---|
| `glide new PATH --template minimal\|desktop\|mobile` | Create a Cargo project with a greeting, a reactive desktop UI, or a responsive preview plus an Android NativeActivity library. |
| `glide init [PATH]` | Add the dependency and starter `.gld`; keep existing Rust sources and UI. |
| `glide run` | Run the Cargo binary and enable `.gld` Hot Reload for disk-backed `UiApp` views. `--no-reload`, `--renderer` and `--gpu` override startup options. |
| `glide build` | Check `.gld` sources and run a Cargo release build. |
| `glide check` | Validate `.gld` syntax and imports, then run `cargo check`. Rust-provided bindings and actions are validated by the application. |
| `glide fmt [--check]` | Format `.gld` and run `cargo fmt`, or report formatting differences. |
| `glide doctor` | Report the Rust tools, Linux dependencies, display environment, and discovered WGPU adapters. |

`run`, `build`, and `check` accept `--target` and `--bin`. Use `--lib --target
aarch64-linux-android` with `build` or `check` for the mobile template's
NativeActivity library. Linking requires the Android NDK; running the library
requires an Activity and an APK built with the Android toolchain.

```sh
cargo run --example minimal -- --watch
GLIDE_RENDERER=vulkan cargo run --example materials
cargo run --example shader_preview -- examples/gradient.wgsl > gradient.ppm
```

## Rendering and platforms

| Platform | Scope |
|---|---|
| Linux x86_64 / Wayland | Vulkan and OpenGL window rendering verified. Select a GPU by name, device ID, or power preference. |
| Linux / X11 and FreeBSD | Shared WGPU backend; dedicated runtime checks remain open. |
| Windows x86_64 | GNU cross-type-checked. GPUI-CE uses D3D11; explicit DX12 selection is unsupported. **Native Windows runtime testing has not been performed.** |
| Android aarch64 | Activity integrations and mobile template are available; see the [verification record](validation/GLIDE.md) for checks and gaps. |
| macOS, iOS, WebAssembly | Explicit Metal/WebGPU selection and native host validation are outside the release scope. |

Linux and FreeBSD windows created through Glide support in-scene Liquid Glass
and custom WGSL passes. The scene effects sample previously painted content
inside the window. On other targets `Glass` uses the portable backdrop filter,
and `effect:` requires a platform guard. Offscreen WGSL previews are a
separate API. See the [Book](docs/en/book.md) for material parameters, shader
contracts, Hot Reload, and platform-specific behavior.

The `component` and `assets` features are enabled by default. Enable
`component` alone for widgets and geometric control marks without the icon
catalog. Use `glide_ui::gpui` and `glide_ui::widgets` for native integration.

See [CHANGELOG.md](CHANGELOG.md), [RELEASE_NOTES.md](RELEASE_NOTES.md), and the
[verification record](validation/GLIDE.md). Build the localized HTML books
and check doctests with `bash validation/docs.sh`.

## License

Apache-2.0; see [LICENSE-APACHE](LICENSE-APACHE) and [NOTICE](NOTICE) for
upstream attribution and bundled licenses.
