# Glide 1.0.0 migration

## Active: rendering, materials, effects

- [x] Add a one-line renderer configuration API for Auto, Vulkan, OpenGL/GLES,
      DirectX 12, Metal, and WebGPU with explicit unsupported-platform errors.
- [x] Select a GPU by performance preference, device name, or adapter ID and
      expose the active renderer and adapter through a public `RendererInfo`.
- [x] Review Berrygram's Liquid Glass and reimplement its blurred-backdrop and
      curved-rim model for Glide, preserving provenance in `NOTICE`.
- [x] Replace sparse blur and tint compositing with separable backdrop blur,
      bevel refraction, correct alpha, and independently tunable finish and light.
- [x] Add Liquid Glass presets and expose material properties on ordinary
      `.gld` containers, buttons/menus (via wrapping), panels, and components.
- [x] Add a reusable custom WGSL effect API with time, pointer, geometry,
      resolution, and user parameters; compose multiple effects per element.
- [x] Add `.gld` `Glass`, `effect`, and `effect-params` support with Hot
      Reload and clear diagnostics.
- [x] Reuse backdrop, blur, and parameter resources; retain bounded copies in
      the ordinary scene path.
- [x] Extend the Gallery with renderer/GPU selection, restart safety, FPS and
      backend metrics, live glass controls, dynamic backgrounds, and shader
      comparisons with `.gld` and Rust snippets. Compare the original, Aurora,
      and Aurora with a pointer-controlled second pass.
- [x] Run Linux regression and GPU tests, inspect the Gallery and Hot Reload
      on Vulkan and OpenGL/Wayland, and update the English, Ukrainian, and
      Russian books. Confirm each material parameter with Vulkan readback.
- [ ] Run the final independent audit before publication.
- [ ] Verify live fractional DPI, FreeBSD, and dedicated GPU/frame-time and
      memory benchmarks. Native DirectX 12, Metal, WebGPU, 3D, and extensive
      rendering optimization are deferred.

Renderer, material, and effect work is implemented. Vulkan and OpenGL requests
are honoured by the vendored WGPU backend on Linux and FreeBSD; DirectX 12,
Metal, and WebGPU return an explicit unsupported-platform error instead of a
silent substitution. Scene glass and custom effects are available on Linux and
FreeBSD; other targets keep the portable backdrop-filter glass. Berrygram
is the visual reference; Apple Liquid Glass parity is not a release claim.
Verification details are recorded in [`validation/GLIDE.md`](validation/GLIDE.md).

## Migration baseline

- [x] Identify the original checkout, release baseline, remote, and proposed crate name.
- [x] Rename the crate and project-owned entry points; preserve attribution and the native API.
- [x] Add `.gld` parsing, diagnostics, Rust state and actions, components, imports, styles, and responsive rendering.
- [x] Add embedded release UI and development reload; test invalid saves, imports, and state retention.
- [x] Build a runnable Gallery with stateful controls, dialogs, notifications, gradients, and a custom Liquid Glass canvas.
- [x] Expose declarative menus, tabs, and tables in the Gallery.
- [x] Add entry transitions, spring-driven opacity, and platform pinch actions to `.gld`.
- [ ] Extend declarative notifications and gestures beyond the current controls and Rust APIs.
- [x] Investigate and type-check iOS and WebAssembly; record current limitations.
- [ ] Complete native integration and runtime checks on the remaining platforms.
- [x] Build the introductory English, Ukrainian, and Russian Book and HTML site; validate examples and structural translation parity.
- [ ] Expand the Book, cookbook, illustrated catalog, and localized API coverage to match the release scope.
- [x] Run regression, rendering, cross-target, performance, and packaging checks; record results and gaps in `validation/GLIDE.md`.
- [ ] After the independent audit and explicit release authorization, publish
      Glide and verify installation and release artifacts. Any retirement of
      prior GitHub releases or crate versions is a separate decision.

## Baseline and design

The original checkout is `/home/useeer/Documents/Default Project`, at
`076f62f` before migration. `AUDIT.md`, `ROADMAP.md`, and `validation/`
record the previous release's tests and remaining gaps. The GPUI-CE Kit
supplies native controls; the vendored Linux/FreeBSD backend supplies
scene backdrop and Wayland integration. Retain both so existing applications
can migrate by changing the dependency and import names.

Use Slint's explicit host callbacks, QML's property bindings, and SwiftUI's
stable list identity as design references. Keep application logic in Rust.
Share the parser and document model between executable-embedded UI and file
loading. Separate GPUI rendering from parsing and state evaluation. Keep
3D, an LSP, and visual editors out of this release.

Use the Diátaxis tutorial, how-to, reference, and explanation categories
for the Book and guides. Verify the package name again at release time;
crates.io returned 404 for `glide-ui` during discovery.

Research: [Slint Rust API](https://docs.rs/slint/latest/slint/),
[QML property binding](https://doc.qt.io/qt-6/qtqml-syntax-propertybinding.html),
[SwiftUI identity](https://developer.apple.com/documentation/swiftui/view/id(_:)),
[React list keys](https://react.dev/learn/rendering-lists),
[Rust Book](https://doc.rust-lang.org/book/),
[Rust Reference](https://doc.rust-lang.org/reference/),
[Diátaxis](https://diataxis.fr/), and the
[Google developer documentation style guide](https://developers.google.com/style/highlights).
