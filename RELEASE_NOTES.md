# GPUI-DE 1.0.0 Release Notes

Release date: 2026-12-02

GPUI-DE 1.0.0 is the first stable release of the GPUI Developer Edition
toolkit, built on GPUI Community Edition and GPUI-CE Kit 0.3.0. It preserves
the `0.1.0` public entry points (`gpui`, `base`, `prelude`, default `component`
and `assets` features) while adding desktop shell integrations, motion
primitives, WGSL validation/preview, and in-scene Liquid Glass effects.

## Platform Support Matrix

GPUI-DE 1.0.0 retains all existing platform implementations. The status below
reflects what was verified for this release:

| Target | Status in 1.0.0 |
|---|---|
| **Linux x86_64 (Wayland)** | **Runtime-verified.** 134 unit/integration tests, 10 ignored GPU/Wayland/tray tests, 22 doctests, Clippy (`0` warnings), and Rustdoc (`-D warnings`) passed. A nested `kwin_wayland --virtual` (KWin 6.8.3) session validated windows, Layer Shell v5 surfaces (`wallpaper` and `panel`), the scene backdrop pass, Liquid Glass pixel output, an inherited `WAYLAND_SOCKET`, keyboard input, and shader hot reload. |
| **Linux x86_64 (X11)** | Built and unit-tested through the shared GPUI-CE Linux backend. Dedicated X11 runtime validation was not part of this release. |
| **FreeBSD** | The Linux/FreeBSD WGPU backend and scene hooks compile from shared sources. **Runtime not verified** (no FreeBSD host available). |
| **Windows x86_64** | Library and examples type-check with `x86_64-pc-windows-gnu`. The MSVC DXBC validation workflow (`validation/windows.ps1`) is included, but a native MSVC build and Windows runtime were **not verified**. Windows Direct3D does not expose the Linux/FreeBSD scene backdrop hook. |
| **Android aarch64** | Library, `android-host` feature, and examples type-check with `aarch64-linux-android`. The signed NativeActivity APK workflow (`validation/android/build-apk.sh`) is included, but APK linking, signing, and device/emulator execution were **not verified**. |

## Highlights in 1.0.0

- **In-scene Liquid Glass & Backdrop Passes:** Bundles the GPUI-CE WGPU
  backend for Linux and FreeBSD (`SceneBackdropPass`, `SceneLiquidGlass`),
  reusing per-frame lens uniform slots and bind groups, copying only clipped
  backdrop regions plus sampling margin, sharing the linear sampler with
  offscreen `LiquidGlass`, and preserving tint and rim lighting over
  transparent backdrops.
- **Shaders & Live Preview:** CPU-side WGSL validation, diagnostics, resource
  inspection, atomic-save file watching (`FileWatch`), offscreen
  `PreviewRenderer` (with non-blocking worker-thread readback in `snapshot`),
  and zero-readback `WindowPreview` presentation on Linux and FreeBSD.
- **Desktop Integration (Linux):** `desktop::wayland` Layer Shell presets and
  `open_layer_window` (reading the Layer Shell version from the active
  connection, supporting inherited `WAYLAND_SOCKET`), `ext-workspace-v1`
  workspace snapshots/actions, XDG Desktop Portal `GlobalShortcutSession`, and
  StatusNotifier `TrayHost` (with explicit `TrayHost::close` D-Bus name
  release) and `TrayItem::menu`.
- **Animation & Motion:** `Timeline` with seek/pause/reversal and
  `sample_baked`, editable versioned JSON `AnimationClip`, `FrameClock`, and
  `MotionGesture` / `Inertia`.
- **Toolkit & Compatibility:** `run`, `LaunchOptions`, `application`,
  `initialize`, `open_window_with`, `widgets`, `Workspace`, `theme`, and
  optional `android-host` Activity bridge.

## Known Limitations & Post-1.0 Work

- Native Windows MSVC/DXBC runtime, Android APK device/emulator execution,
  and FreeBSD runtime remain unverified.
- Live XDG Desktop Portal global shortcut consent dialogs, live tray item
  actions, and `ext-workspace-v1` actions on a compatible compositor remain
  open for post-1.0 testing (see [ROADMAP.md](ROADMAP.md)).
- Upstreaming `SceneBackdropPass` to `gpui_ce_wgpu` and `gpui_ce_linux` is
  planned for a future minor release to remove the vendored backend snapshot.
