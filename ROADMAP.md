# GPUI-DE 1.0 release checkpoint

Goal: a native Rust UI SDK for Linux, Windows, and Android, preserving existing
GPUI-DE call sites and the fluent GPUI element API. Keep the release unpublished
until implementation and validation are complete.

## Progress

- Baseline: `33e6dca` (`0.1.0`), GPUI Community Edition and GPUI-CE Kit 0.3.0.
- Startup and widgets: `src/app.rs` shares initialization across the simple and
  advanced paths; `src/widgets.rs` exposes the existing Kit implementations.
  Legacy paths and the explicit `assets` feature remain supported. The default
  app no longer registers an embedded icon source.
- Wayland: `src/desktop/wayland.rs` prepares validated layer dimensions and
  panel and wallpaper presets for the existing GPUI-CE backend. The Kit
  root paints the theme background; use a raw GPUI root for transparent
  shell surfaces. Live compositor validation is pending.
- Motion: `src/animation/timeline.rs` adds a caller-driven playhead with
  editing and preview controls, reversible playback, and precomputed samples
  using Kit keyframe interpolation. `Glass` skips its filter at zero radius.
- WGSL: `src/shaders.rs` and `src/shaders/file.rs` provide CPU-side validation,
  diagnostics, resource reflection, and on-demand reload with the last valid
  source retained. Naga is a dependency (MIT OR Apache-2.0); see `NOTICE`.
- Verification: Linux unit tests, doctests and Rustdoc passed without opening
  windows. Android `aarch64-linux-android` passed `cargo check --lib`. Windows
  `x86_64-pc-windows-gnu` passed check-only using LLVM resource tools and
  `GPUI_RENDER_ALLOW_MISSING_DXBC=1`; validate compiled DXBC and runtime on
  Windows before release. `Cargo.lock` is generated locally and ignored.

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

1. **Widget coverage and API:** check real keyboard/focus, a11y, defaults
   without bundled SVGs, styling precedence, and platform-specific behavior.
   Fill confirmed gaps with native elements. Audit exported types, existing
   callers, and semver policy before freezing names. Do not add a gallery.
2. **Effects and shaders:** GPUI-CE 0.3 does not expose a programmable scene
   pass. Determine the portable renderer hook or offscreen path first, then
   implement uniform/texture binding, pass composition, effects, last-good
   pipelines, file watching and editor preview rendering. Cover headless GPU
   validation and per-backend limits.
3. **Animation:** reuse Kit timing, easing, keyframes, interpolation, springs,
   transitions, and sequences. Build on the clock-independent playhead with
   GPUI scheduling, gesture/inertia integration, composition, file formats
   and reload. Verify redraws stop when playback settles.
4. **Desktop:** extend the existing Linux Layer Shell, input-region and
   fractional-scale backend. Verify roles, focus, monitor selection and VRR.
   Add global shortcuts, workspaces and tray through separately scoped
   protocol or service integrations. Keep COSMIC-specific handling separate;
   leave COSMIC Comp unchanged.
5. **Performance and release:** record startup, idle memory, minimal release
   binary size, input latency and frame pacing baselines before optimization.
   Verify dead-code elimination and lazy initialization. Finish Rustdoc and
   compile examples, run focused Linux/Windows/Android checks, and conduct
   interactive validation only with permission. Commit each completed milestone;
   push once GitHub authentication is available.
