# Glide 1.0.0 release candidate verification

2026-12-05 · Linux x86_64, KDE Wayland, Rust 1.100.1 unless noted.
Current audit dispositions are in `AUDIT.md` in the source repository.

## Platform and rendering

| Target | Evidence |
|---|---|
| Linux x86_64 / Wayland | Actual Vulkan (RADV RENOIR, `0x1638`) and OpenGL (radeonsi, Renoir) windows and screenshots. |
| Linux X11 | Shared backend covered by tests; an earlier migration check mapped the Gallery through XWayland. No dedicated X11 runtime pass. |
| Windows GNU x86_64 | Default-feature library, CLI and examples type-checked with `GPUI_RENDER_ALLOW_MISSING_DXBC=1 RC=llvm-windres cargo check --locked --workspace --target x86_64-pc-windows-gnu --lib --bins --examples`. All-feature cross-check was blocked by the missing MinGW C compiler for Tree-sitter. The type-check override omits the upstream D3D11 shader objects. **Native Windows build/runtime testing has not been performed.** |
| Android ARM64 | The two `android-host` examples and generated mobile `cdylib` type-checked. The generated library also built in release mode through `glide build --lib --target aarch64-linux-android` using Android NDK r28c (API 28). `llvm-readelf` confirmed the `ANativeActivity_onCreate` export in `libmobile_app.so`. APK packaging and device runtime were not exercised. |
| FreeBSD x86_64 | Shares the Linux WGPU backend; no FreeBSD runtime or suitable sysroot. |
| macOS ARM64 / iOS ARM64 | Earlier migration type-checks only. No native runtime or iOS app host verified. |
| WebAssembly | Earlier diagnostic type-check used an unstable Rust feature required by the upstream thread dependency. No stable browser build or runtime verified. |

Windows' pinned `gpui_ce_platform` calls `gpui_ce_windows::WindowsPlatform`,
whose `window.rs` constructs `DirectXRenderer` around a D3D11 device. WGPU's
DX12 feature does not change that window path. Glide rejects explicit DX12
requests; enabling them requires a WGPU Windows surface integration rather
than a second DirectX renderer.

The final Gallery process exercised imported `.gld` updates, Liquid Glass, and
three panels showing the original, Aurora, and Aurora followed by Focus. On
both renderers, a malformed `.gld` import reported the source location and
left the interface visible. A WGSL edit changed the fragment input to
`@location(1)`, valid in isolation but incompatible with the vertex output.
WGPU rejected the edit while the previous effect continued rendering. A valid
replacement updated the Aurora panels while the unfiltered panel stayed the
same RGB at the sampled coordinate `(230, 265)` (`21, 40, 64`) on both backends.
The original and recovered photos also showed visible blur and refraction on
overlapping colored shapes.

The local artifacts are `/tmp/opencode/glide-final-visual/{vulkan,opengl}/`
(`gallery.png`, `rejected-edits.png`, `recovered.png`, `effects-*.png`, and
backend logs). The Gallery app was removed after capture. Run
`GLIDE_RENDERER=vulkan cargo run --example materials` or set
`GLIDE_RENDERER=opengl` to render the retained example. The optical blur uses
two cropped intermediates and cached bindings; the backdrop snapshot is still
shared at window size. Headless `WGPU_BACKEND=gl` previously failed to create a
surfaceless device on this host (`Device(Lost)`); OpenGL evidence is from live
Wayland presentation.

## Build, test, and CLI checks

| Check | Command or evidence |
|---|---|
| Host regression suite | `cargo test --locked --workspace --all-features --lib --bins`: 154 framework tests and 2 CLI tests passed, with 16 opt-in framework tests. Includes Rust action dispatch, separate nested IDs, retained controls, `.gld` reload and CLI init preservation. The earlier all-target host suite also passed. |
| Vulkan GPU regressions | `WGPU_BACKEND=vulkan cargo test --locked --all-features --lib effects:: -- --include-ignored` and the equivalent `shaders::` suite: 20 effect tests and 6 shader tests passed. Includes material pixel readback, cache reuse, and GPU-rejected shader reload. |
| Lints and formatting | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` and `cargo fmt --all -- --check`. |
| Feature boundaries | `cargo check --locked --no-default-features` and `cargo check --locked --no-default-features --features component` passed. |
| Documentation | `RUSTDOCFLAGS='-D warnings' bash validation/docs.sh`: 32 doctests, English/Ukrainian/Russian outline and example parity, HTML and Rust API docs. |
| Release and minimum Rust version | `cargo build --locked --release --workspace --examples`; `cargo +1.95.0 check --locked --workspace --lib --bins --examples`. |
| Package and install | `cargo package --locked --workspace --allow-dirty` built and verified both archives, using Cargo's temporary registry for the dependency between them. `cargo install --locked --path glide-cli` installed `glide` into an isolated root. |
| Templates and commands | `glide new --glide-path` generated each template; all three passed `glide fmt`, `glide fmt --check`, `glide check` and `glide build` on Linux. Tests validate the template bindings at compact and wide viewports. `glide init` preserved the existing Rust source and subsequent `init` kept the existing `.gld`. `glide doctor` found RADV and NVIDIA Vulkan adapters and a headless NVIDIA OpenGL adapter. Negative CLI checks reported missing imports, formatting differences, and unsupported DX12. |

`glide run --renderer vulkan --gpu id:0x1638 --target x86_64-unknown-linux-gnu`
opened the generated minimal app. The malformed edit produced a source
diagnostic; the repaired label appeared without restarting (see `cli-*.png`
in the same local artifact directory). The generated desktop and mobile
preview release executables ran from a directory without their `.gld`
sources. The retained materials example opened on both Vulkan and OpenGL.

In the earlier migration baseline, a local `cargo bench --bench gld` measured
about 2 µs to parse a small document and about 0.66 ms to resolve 1,000 keyed
rows. These timings exclude GPU work and display latency.

## Outstanding verification

Independent final audit; native Windows runtime and DXBC generation; Android
APK packaging and device execution; FreeBSD and macOS runtime; dedicated X11,
fractional DPI, live accessibility, desktop portals and tray interaction.
No packages were published and no previous release was retired.
