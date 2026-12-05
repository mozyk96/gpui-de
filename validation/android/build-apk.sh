#!/usr/bin/env bash
set -euo pipefail

fixture=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
: "${ANDROID_SDK_ROOT:?set ANDROID_SDK_ROOT to an installed Android SDK}"
ndk=${ANDROID_NDK_HOME:-"$ANDROID_SDK_ROOT/ndk/28.2.13676358"}
build_tools="$ANDROID_SDK_ROOT/build-tools/35.0.0"
tools="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
platform="$ANDROID_SDK_ROOT/platforms/android-35/android.jar"
out=${CARGO_TARGET_DIR:-"$fixture/../../target/android-validation"}
mkdir -p "$out"
out=$(cd "$out" && pwd)
export CARGO_TARGET_DIR="$out"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$tools/aarch64-linux-android28-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export CXX_aarch64_linux_android="$tools/aarch64-linux-android28-clang++"
export AR_aarch64_linux_android="$tools/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"

cargo build --manifest-path "$fixture/../../Cargo.toml" --locked --release \
    --target aarch64-linux-android --features android-host --example android_apk
library="$out/aarch64-linux-android/release/examples/libandroid_apk.so"
"$tools/llvm-readelf" --dyn-syms --wide "$library" | grep ' ANativeActivity_onCreate$'
"$build_tools/aapt2" link --manifest "$fixture/AndroidManifest.xml" -I "$platform" \
    -o "$out/unsigned.apk"
python3 - "$out/unsigned.apk" "$library" <<'PY'
from pathlib import Path
import sys
from zipfile import ZIP_STORED, ZipFile

apk, library = map(Path, sys.argv[1:])
with ZipFile(apk, "a", compression=ZIP_STORED) as archive:
    archive.write(library, f"lib/arm64-v8a/{library.name}")
PY
"$build_tools/zipalign" -P 16 -f 4 "$out/unsigned.apk" "$out/aligned.apk"
if [[ ! -f "$out/validation.keystore" ]]; then
    keytool -genkeypair -keystore "$out/validation.keystore" -storepass android \
        -keypass android -alias validation -keyalg RSA -keysize 2048 \
        -validity 3650 -dname "CN=Glide Android Validation"
fi
"$build_tools/apksigner" sign --ks "$out/validation.keystore" --ks-pass pass:android \
    --out "$out/glide-ui-validation.apk" "$out/aligned.apk"
"$build_tools/apksigner" verify --verbose "$out/glide-ui-validation.apk"
"$build_tools/zipalign" -c -P 16 4 "$out/glide-ui-validation.apk"
