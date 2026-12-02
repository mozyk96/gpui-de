# GPUI-DE 1.0 validation

## Linux: compositor and graphical regression

Use a nested KWin on a Wayland desktop. The validation windows are created
on the nested socket; the outer desktop remains the host. The launcher
requires KWin, `dbus-run-session`, Bash, Python 3, `patch`, and Cargo.

```sh
bash validation/linux-wayland.sh
```

The fixture draws a wallpaper and a panel using Layer Shell and opens a
normal GPUI Kit application. Check these results:

1. `LAYER` reports the configured output dimensions, panel height, and scale.
   The wallpaper is pointer-transparent. The panel remains at the top.
   Click the lower-right layer and press Space to check on-demand keyboard
   focus, then click the normal application to switch back.
2. `BACKDROP_PIXELS` compares three pixels from the actual GPUI render pass.
   The red pixel outside the lens stays red; the red edge inside the lens
   mixes with the adjacent green through refraction and blur. The
   foreground square painted after the lens retains its original color.
3. Click the checkbox and activate the button with both pointer and keyboard.
   `CHECKED` and `ACTIVATED` report the state mutations. The button starts a
   two-second GPUI animation; wait for `FRAMES`.
4. Edit the temporary WGSL file printed by the launcher. Insert invalid WGSL
   and verify `SHADER_ERROR` and the last rendered image. Fix the WGSL and
   verify `SHADER_RELOADED` and the new image.

`HANDLER_TO_FRAME_MS` starts in the input callback and ends at GPUI's
next-frame callback. `FRAMES` describes intervals between live GPUI renders.
These are application timestamps; use compositor presentation feedback or an
external measurement to establish display latency.

The patched renderer is built from crates.io `gpui_ce_wgpu` 0.3.0 at the
revision recorded by `tools/cargo-scene-backdrop.py`. Use the same launcher to
run effect tests, for example:

```sh
python3 tools/cargo-scene-backdrop.py clippy --example live_validation -- -D warnings
```

The patch adds a GPU-only snapshot at each effect boundary. A custom pass
receives the current layer, separate from its destination, and executes in
GPUI draw order. The snapshot is layer-local inside isolated filter groups.
The current path copies the whole target per effect, and the lens clips writes
to its bounds and the current GPUI content mask. This API is exposed only in
the patched build. Normal registry builds retain the stock GPUI renderer and
the existing `Glass` and offscreen `LiquidGlass` APIs.

To use the patched renderer in another application that depends on GPUI-DE,
run these commands from the SDK checkout. The application is the Cargo
root, so it must receive the dependency override:

```sh
renderer=$(python3 tools/cargo-scene-backdrop.py --print-renderer-path)
GPUI_DE_SCENE_BACKDROP=1 cargo \
  --config "patch.crates-io.gpui_ce_wgpu.path='$renderer'" \
  build --manifest-path /path/to/app/Cargo.toml
```

`SceneLiquidGlass::paint` is called from a GPUI canvas paint callback. Draw
the scene behind the lens first and its foreground content afterwards. For
custom shaders use `paint_scene_backdrop` and honor the content mask and
premultiplied-alpha contract in its Rustdoc.

## Windows: native DXBC

On x64 Windows with MSVC Build Tools, the Windows SDK, and Rust 1.95.0 for
`x86_64-pc-windows-msvc`:

```powershell
./validation/windows.ps1
```

The script builds native examples, checks the generated Direct3D shader
containers, and runs the non-interactive test suite. The manually dispatched
`Native release validation` workflow archives the resulting executables.
On a Windows desktop, run `minimal.exe`, click the counter, verify that the
background blur and input work, and test the native GPU path independently
by running `shader_preview.exe`.

## Android: signed NativeActivity APK

On x64 Linux, install Rust 1.95.0 with `aarch64-linux-android`, JDK tooling,
Android platform 35, build-tools 35.0.0, and NDK 28.2.13676358. Set
`ANDROID_SDK_ROOT` to that SDK and run:

```sh
RUSTUP_TOOLCHAIN=1.95.0 bash validation/android/build-apk.sh
```

The script builds the ARM64 library, verifies its NativeActivity export,
packages it uncompressed in a 16 KiB-aligned APK, signs it with a validation
key, and verifies the signature. The manually dispatched workflow archives the
APK. On a matching ARM64 test device or emulator:

```sh
adb install -r target/android-validation/gpui-de-validation.apk
adb shell am start -n org.gpui_de.validation/android.app.NativeActivity
```

Tap the counter, rotate the device, switch away and resume, and confirm
that the surface, touch input, and Activity lifecycle remain functional.
