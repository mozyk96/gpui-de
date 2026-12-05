# Glide migration verification

The native GPUI-DE 1.0.0 baseline is commit `076f62f`. The migration is
under development at package version `1.0.0`. This record separates check,
build, runtime, and publication results.

| Target | Verification |
|---|---|
| Linux x86_64 | All-feature regression tests, headless native widget and GPU tests, and release Gallery build. Wayland presented a new Vulkan-rendered frame after an invalid import save was repaired. The same Gallery binary mapped a window using the X11 backend on XWayland. |
| Windows x86_64 GNU | Library and examples type-checked with LLVM resource tools and `GPUI_RENDER_ALLOW_MISSING_DXBC=1`. This does not validate native MSVC shader generation or Windows runtime behavior. |
| Android ARM64 | Library and examples type-checked with `android-host`. An APK was not built or run in this migration. |
| macOS ARM64 | Library and examples type-checked. The dependency `block` reported a future compiler-compatibility warning. No native link or GUI run. |
| iOS ARM64 | Library type-checked. No app host, native link, simulator, or device test. |
| FreeBSD x86_64 | Linux-hosted cross-check requires a FreeBSD fontconfig/sysroot. The fontconfig dynamic-loading workaround does not compile with the current dependency set. Runtime untested. |
| WebAssembly | Library type-checked in a diagnostic run enabling the required unstable Rust feature for `wasm_thread`. Stable Rust rejects that upstream dependency. No browser application was built or run. |

Rust 1.95.0 checked the library and Gallery on Linux. The three books are
compiled as rustdoc examples. `bash validation/docs.sh` checks their
numbered sections, component rows, and code samples and generates the site.

## Performance

`cargo bench --locked --bench gld` runs on the optimized compiler profile
and reports mean wall-clock times. On an AMD Ryzen 5 5600H with Rust
1.100.1, a small document parsed in about 2 µs. The 1,000-row keyed component
tree took 794 µs before the resolver stopped cloning the Rust list and
646 µs afterwards in the same workload. This is a local measurement of
parsing and evaluation, excluding GPU drawing and display latency.

## Renderer, materials, and effects

- On Linux/KDE Wayland, the Gallery created a Vulkan window on AMD Radeon
  (RADV RENOIR, device `0x1638`) and an OpenGL window on the display's
  integrated Radeon adapter. An explicit Vulkan request for the NVIDIA
  GTX 1650 (`0x1f9d`) also opened the Gallery. The headless probe's EGL adapter
  list differed from the live Wayland display, so the Gallery's OpenGL
  control uses the display adapter. Requesting a nonexistent Vulkan adapter
  exited with an error that listed the available adapters.
- Visually checked the layered Liquid Glass demo and the original/two-pass
  shader comparison at 1× scale. Narrowing the Gallery below 620 logical
  pixels switched it to its compact layout. A malformed shader edit produced a source
  diagnostic, then an atomic replacement changed the visible effect without
  restarting the Gallery.
- Offscreen GPU tests exercise refraction, preservation of pixels outside
  the lens, bind-group reuse, and a custom effect with a bound texture.
  Device/format pipeline reuse and per-frame uniform slots keep steady-state
  preparation separate from first-use compilation. Backdrop copies are
  restricted to the clipped effect region plus its sampling reach; passes
  still use a reusable full-size snapshot.
- A local `cargo bench --bench gld` run measured 1.93 µs for parsing a small
  document and 659.75 µs for resolving 1,000 keyed rows. These are CPU
  parse/resolve results; the Gallery's FPS is an estimate of UI rendering
  cadence and does not measure GPU execution, VRAM, or display latency.
- Explicit DirectX 12, Metal, and WebGPU requests are unsupported by
  Glide's configurable renderer. The Windows GNU Gallery was type-checked
  with `GPUI_RENDER_ALLOW_MISSING_DXBC=1`; Windows and FreeBSD runtimes were
  not exercised. Live fractional DPI, dedicated GPU and memory benchmarks,
  and comparison with Apple's material remain open.

### Liquid Glass completion

- The material uses a separate Gaussian backdrop blur, rounded-bevel
  refraction, and premultiplied scene compositing. See `NOTICE` for the
  Berrygram reference and licensing boundary.
- `cargo test --locked --all-features --lib` passed (153 tests; 13 opt-in).
  `WGPU_BACKEND=vulkan cargo test --locked --all-features --lib effects::
  -- --include-ignored` passed all 17 effect tests. Readback checks each
  material input independently, including tint channels, light axes,
  reduced checker contrast under wide blur, coverage outside the lens,
  and suppression of hidden RGB at transparent edges.
- Captured actual Gallery frames on KDE Wayland: Vulkan on Radeon/RADV
  RENOIR and OpenGL on Radeon/radeonsi. Both showed the frosted preset, a
  low-opacity lens with the refracted grid still visible, and the two-pass
  WGSL comparison. An invalid shader save kept a valid frame and produced a
  diagnostic; a valid replacement changed the Aurora pixels on both
  backends while the original panel stayed unchanged.
- On this machine, `WGPU_BACKEND=gl` fails to create the surfaceless device
  (`Device(Lost)`), including with serial tests and Mesa software rendering
  requested. OpenGL evidence for this change comes from the Wayland window.
- Zero blur skips both passes. Nonzero blur uses two reusable full-size
  intermediates and limits work to the lens and its sampling margin in a
  scene. Radii greater than 24 device pixels spread the capped kernel over a
  larger area, so very large radii can retain fine patterns. Opacity groups
  that inherit a backdrop use a full-scene snapshot. GPU timing, memory
  profiling, and further optimization are deferred.
- `bash validation/docs.sh` passed the localized outline/example checks,
  31 doctests, and three-language site generation.

## Remaining release work

- Run the independent release audit after the graphical changes.
- Exercise the Windows native build and GUI, Android touch and lifecycle on
  device, macOS and FreeBSD runtimes, and platform accessibility with a live
  assistive-technology client.
- Complete the advanced localized reference and catalog, and the remaining
  declarative motion and gesture APIs listed in [`PLAN.md`](../PLAN.md).
- Verify the new GitHub and crates.io artifacts before retiring the previous
  releases. No previous artifact has been removed or yanked.
