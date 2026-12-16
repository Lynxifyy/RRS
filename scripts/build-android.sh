#!/usr/bin/env bash
# Cross-compile the JNI bridge for the Android ABIs used by the app.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SDK="${ANDROID_HOME:-/workspace/tools/android-sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | tail -1)}"
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
API="${ANDROID_API:-24}"
export PATH="$HOME/.cargo/bin:$PATH"

build() {
    local abi="$1" target="$2" cc="$3"
    local env_target="${target//-/_}"
    export "CC_${env_target}=${TOOLCHAIN}/${cc}${API}-clang"
    export "AR_${env_target}=${TOOLCHAIN}/llvm-ar"
    export "RANLIB_${env_target}=${TOOLCHAIN}/llvm-ranlib"
    export "CARGO_TARGET_$(echo "$target" | tr 'a-z-' 'A-Z_')_LINKER=${TOOLCHAIN}/${cc}${API}-clang"
    echo "==> $abi ($target)"
    cargo build -p rrs-android-bridge --release --target "$target"
    mkdir -p "$ROOT/android/app/src/main/jniLibs/$abi"
    cp "$ROOT/target/$target/release/librrs_android_bridge.so" \
       "$ROOT/android/app/src/main/jniLibs/$abi/librrs_android_bridge.so"
}

case "${1:-all}" in
    x86_64) build x86_64 x86_64-linux-android x86_64-linux-android ;;
    arm64)  build arm64-v8a aarch64-linux-android aarch64-linux-android ;;
    all)
        build x86_64 x86_64-linux-android x86_64-linux-android
        build arm64-v8a aarch64-linux-android aarch64-linux-android
        ;;
    *) echo "usage: $0 [x86_64|arm64|all]" >&2; exit 2 ;;
esac
echo "done"
