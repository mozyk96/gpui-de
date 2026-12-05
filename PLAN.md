# Glide 1.0.0 release candidate

1. [x] Validate the 12 audit findings, correct the confirmed issues, and
   record regressions and resolution evidence in [AUDIT.md](AUDIT.md).
2. [x] Trace Windows startup and try the available cross-check. The pinned
   Windows platform owns a D3D11 window renderer; DX12 through WGPU needs
   upstream window integration. Explicit requests now fail with a diagnostic.
3. [x] Ship `app(...).load(...).run()`, context-free handlers, typed state,
   window and renderer configuration, and retain native GPUI integration.
4. [x] Add the installable `glide` CLI and verify its Cargo workflows and
   minimal, desktop and mobile templates. The mobile library links for Android
   ARM64; APK packaging and device runtime remain open.
5. [x] Exercise Gallery on Vulkan and OpenGL with invalid and repaired `.gld`
   and WGSL saves. Remove the Gallery after capture and retain the core
   examples, material shaders, and regression tests.
6. [x] Update English, Ukrainian, and Russian books, release information, and
   validation records. Keep upstream licenses and attribution.
7. [ ] Independent final audit. Use [validation/GLIDE.md](validation/GLIDE.md)
   for the verification results and remaining platform gaps.
8. [ ] Publish only after the final audit and explicit authorization. Remote
   rename and retirement of prior releases are separate decisions.

## Deferred

- Native Windows build and runtime, Android APK packaging and device lifecycle,
  FreeBSD and macOS runtime, dedicated Linux X11, live fractional DPI and
  assistive-technology testing.
- DX12 window integration pending upstream support; explicit Metal and
  WebGPU selection, 3D, and extensive GPU optimization.
- Additional declarative gestures and notifications, and dedicated GPU
  frame-time and memory profiling.

## Research

- [wgpu 29 Device](https://docs.rs/wgpu/29.0.4/wgpu/struct.Device.html)
  and [Cargo dependency locations](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#multiple-locations)
  guided GPU error scopes and the CLI's pre-publication path override.
- [Cargo packaging](https://doc.rust-lang.org/cargo/commands/cargo-package.html)
  and [installation](https://doc.rust-lang.org/cargo/commands/cargo-install.html)
  guided archive and local installation checks.
- [GPUI-CE](https://gpui-ce.github.io/) and the pinned `gpui_ce_platform`
  and `gpui_ce_windows` 0.3.0 sources establish the native platform boundary.
- [React list keys](https://react.dev/learn/rendering-lists) and
  [Diátaxis](https://diataxis.fr/) informed stable row identity and the
  structure of the localized books.
