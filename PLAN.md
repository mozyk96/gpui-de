# Glide 1.0.0 migration

- [x] Identify the original checkout, release baseline, remote, and proposed crate name.
- [x] Rename the crate and project-owned entry points; preserve attribution and the native API.
- [ ] Add `.gld` parsing, diagnostics, Rust state and actions, components, imports, styles, and responsive rendering.
- [ ] Add embedded release UI and development reload; test invalid saves, imports, and state retention.
- [ ] Build Glide Gallery and extend controls, customization, effects, and interaction using the existing backend.
- [ ] Validate native integrations and platform support; document iOS and WebAssembly feasibility.
- [ ] Build the English, Ukrainian, and Russian Book, reference, catalog, cookbook, and guides; validate examples and translation parity.
- [ ] Run grouped regression, rendering, platform, performance, and packaging checks.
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
