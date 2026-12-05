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

## Remaining release work

- Exercise the Windows native build and GUI, Android touch and lifecycle on
  device, macOS and FreeBSD runtimes, and platform accessibility with a live
  assistive-technology client.
- Complete the advanced localized reference and catalog, and the remaining
  declarative motion and gesture APIs listed in [`PLAN.md`](../PLAN.md).
- Verify the new GitHub and crates.io artifacts before retiring the previous
  releases. No previous artifact has been removed or yanked.
