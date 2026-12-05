# Glide 1.0.0 migration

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
- [ ] Publish Glide and verify installation and release artifacts; then retire the previous GitHub releases and yank the previous crate versions.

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
crates.io returned 404 for `glide-ui` during discovery. Do not retire the
old artifacts until the new release has been verified.

Research: [Slint Rust API](https://docs.rs/slint/latest/slint/),
[QML property binding](https://doc.qt.io/qt-6/qtqml-syntax-propertybinding.html),
[SwiftUI identity](https://developer.apple.com/documentation/swiftui/view/id(_:)),
[React list keys](https://react.dev/learn/rendering-lists),
[Rust Book](https://doc.rust-lang.org/book/),
[Rust Reference](https://doc.rust-lang.org/reference/),
[Diátaxis](https://diataxis.fr/), and the
[Google developer documentation style guide](https://developers.google.com/style/highlights).
