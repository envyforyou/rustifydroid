#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -n 1)}"
BUILD_TOOLS="${ANDROID_BUILD_TOOLS:-$(ls -d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -n 1)}"
if [[ -z "${ANDROID_PLATFORM_JAR:-}" ]]; then
    newest_platform="$(ls -d "$SDK"/platforms/android-* 2>/dev/null | sort -V | tail -n 1)"
    PLATFORM_JAR="${newest_platform:-$SDK/platforms/android-36}/android.jar"
else
    PLATFORM_JAR="$ANDROID_PLATFORM_JAR"
fi

MIN_SDK=23
TARGET_SDK="${ANDROID_TARGET_SDK:-37}"
PROFILE="release"
ABIS="arm64-v8a,armeabi-v7a,x86_64,x86"
OUT_DIR="$ROOT/target/android"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug) PROFILE="debug"; shift ;;
        --abis) ABIS="$2"; shift 2 ;;
        --out) OUT_DIR="$2"; shift 2 ;;
        -h|--help)
            echo "Usage: $0 [--debug] [--abis arm64-v8a,armeabi-v7a[,x86_64,x86]] [--out DIR]"
            exit 0
            ;;
        *) echo "Unknown argument: $1" >&2; exit 1 ;;
    esac
done

for tool in cargo javac keytool zip python3; do
    command -v "$tool" >/dev/null || { echo "Missing required tool: $tool" >&2; exit 1; }
done
[[ -d "$NDK" ]] || { echo "Android NDK not found under $SDK/ndk" >&2; exit 1; }
[[ -d "$BUILD_TOOLS" ]] || { echo "Android build-tools not found under $SDK/build-tools" >&2; exit 1; }
[[ -f "$PLATFORM_JAR" ]] || { echo "Android platform jar not found: $PLATFORM_JAR" >&2; exit 1; }

AAPT2="$BUILD_TOOLS/aapt2"
D8="$BUILD_TOOLS/d8"
ZIPALIGN="$BUILD_TOOLS/zipalign"
APKSIGNER="$BUILD_TOOLS/apksigner"
NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"

echo "==> SDK: $SDK"
echo "==> NDK: $NDK"
echo "==> Build-Tools: $BUILD_TOOLS"
echo "==> Profile: $PROFILE | ABIs: $ABIS | minSdk: $MIN_SDK | targetSdk: $TARGET_SDK"

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
WORK="$OUT_DIR/work"
rm -rf "$WORK"
mkdir -p "$WORK/gen" "$WORK/classes" "$WORK/res/mipmap-mdpi" "$WORK/res/mipmap-hdpi" \
    "$WORK/res/mipmap-xhdpi" "$WORK/res/mipmap-xxhdpi" "$WORK/res/mipmap-xxxhdpi" \
    "$WORK/apk/lib"

# 1. Generate launcher mipmap icons from assets/rustify_logo_512.png.
python3 - "$ROOT/assets/rustify_logo_512.png" "$WORK/res" <<'PY'
import sys
from pathlib import Path
src = Path(sys.argv[1])
out = Path(sys.argv[2])
sizes = {
    "mipmap-mdpi": 48,
    "mipmap-hdpi": 72,
    "mipmap-xhdpi": 96,
    "mipmap-xxhdpi": 144,
    "mipmap-xxxhdpi": 192,
}
try:
    from PIL import Image
    img = Image.open(src).convert("RGBA")
    for folder, px in sizes.items():
        img.resize((px, px), Image.LANCZOS).save(out / folder / "ic_launcher.png")
except Exception:
    import subprocess
    for folder, px in sizes.items():
        subprocess.check_call(["convert", str(src), "-resize", f"{px}x{px}", str(out / folder / "ic_launcher.png")])
PY

# 2. Compile Rust cdylib for every requested ABI (with 16 KB ELF page alignment for Android 15/16/17).
CARGO_FLAG=""
PROFILE_DIR="debug"
if [[ "$PROFILE" == "release" ]]; then
    CARGO_FLAG="--release"
    PROFILE_DIR="release"
fi

if [[ "$PROFILE" == "release" ]]; then
    # Size- and startup-optimized Android release build across all ABI classes.
    export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
    export CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-1}"
    export CARGO_PROFILE_RELEASE_OPT_LEVEL="${CARGO_PROFILE_RELEASE_OPT_LEVEL:-s}"
    export CARGO_PROFILE_RELEASE_STRIP="${CARGO_PROFILE_RELEASE_STRIP:-symbols}"
    export CARGO_PROFILE_RELEASE_INCREMENTAL="${CARGO_PROFILE_RELEASE_INCREMENTAL:-false}"
fi

mapfile -t ABI_LIST < <(echo "$ABIS" | tr ',' '\n')
for abi in "${ABI_LIST[@]}"; do
    case "$abi" in
        arm64-v8a)
            triple="aarch64-linux-android"
            clang="aarch64-linux-android${MIN_SDK}-clang"
            rustflags_env="CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS"
            linker_env="CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
            cc_env="CC_aarch64_linux_android"
            cxx_env="CXX_aarch64_linux_android"
            ar_env="AR_aarch64_linux_android"
            ranlib_env="RANLIB_aarch64_linux_android"
            clangxx="aarch64-linux-android${MIN_SDK}-clang++"
            ;;
        armeabi-v7a)
            triple="armv7-linux-androideabi"
            clang="armv7a-linux-androideabi${MIN_SDK}-clang"
            rustflags_env="CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS"
            linker_env="CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER"
            cc_env="CC_armv7_linux_androideabi"
            cxx_env="CXX_armv7_linux_androideabi"
            ar_env="AR_armv7_linux_androideabi"
            ranlib_env="RANLIB_armv7_linux_androideabi"
            clangxx="armv7a-linux-androideabi${MIN_SDK}-clang++"
            ;;
        x86_64)
            triple="x86_64-linux-android"
            clang="x86_64-linux-android${MIN_SDK}-clang"
            rustflags_env="CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS"
            linker_env="CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER"
            cc_env="CC_x86_64_linux_android"
            cxx_env="CXX_x86_64_linux_android"
            ar_env="AR_x86_64_linux_android"
            ranlib_env="RANLIB_x86_64_linux_android"
            clangxx="x86_64-linux-android${MIN_SDK}-clang++"
            ;;
        x86)
            triple="i686-linux-android"
            clang="i686-linux-android${MIN_SDK}-clang"
            rustflags_env="CARGO_TARGET_I686_LINUX_ANDROID_RUSTFLAGS"
            linker_env="CARGO_TARGET_I686_LINUX_ANDROID_LINKER"
            cc_env="CC_i686_linux_android"
            cxx_env="CXX_i686_linux_android"
            ar_env="AR_i686_linux_android"
            ranlib_env="RANLIB_i686_linux_android"
            clangxx="i686-linux-android${MIN_SDK}-clang++"
            ;;
        *)
            echo "Unsupported ABI: $abi" >&2
            exit 1
            ;;
    esac

    echo "==> Building librustify.so for $abi ($triple)..."
    env \
        "$linker_env=$NDK_BIN/$clang" \
        "$cc_env=$NDK_BIN/$clang" \
        "$cxx_env=$NDK_BIN/$clangxx" \
        "$ar_env=$NDK_BIN/llvm-ar" \
        "$ranlib_env=$NDK_BIN/llvm-ranlib" \
        "$rustflags_env=-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--build-id=sha1 -C link-arg=-Wl,--gc-sections" \
        cargo build --manifest-path "$ROOT/Cargo.toml" -p rustify --lib --target "$triple" $CARGO_FLAG

    mkdir -p "$WORK/apk/lib/$abi"
    cp "$ROOT/target/$triple/$PROFILE_DIR/librustify.so" "$WORK/apk/lib/$abi/librustify.so"
    if [[ "$PROFILE" == "release" ]]; then
        "$NDK_BIN/llvm-strip" --strip-unneeded "$WORK/apk/lib/$abi/librustify.so"
    fi
done

# 3. Compile Android resources and link base APK with aapt2.
echo "==> Compiling and linking Android resources..."
"$AAPT2" compile --dir "$ROOT/android/res" -o "$WORK/res.zip"
"$AAPT2" compile --dir "$WORK/res" -o "$WORK/icons.zip"
"$AAPT2" link \
    -o "$WORK/base.apk" \
    -I "$PLATFORM_JAR" \
    --manifest "$ROOT/android/AndroidManifest.xml" \
    --java "$WORK/gen" \
    --min-sdk-version "$MIN_SDK" \
    --target-sdk-version "$TARGET_SDK" \
    "$WORK/res.zip" "$WORK/icons.zip"

# 4. Compile Java sources (bytecode level 8 for Android 6.0 through Android 17).
echo "==> Compiling Java sources..."
mapfile -t JAVA_FILES < <(find "$ROOT/android/src" "$WORK/gen" -name '*.java' | sort)
javac --release 8 -cp "$PLATFORM_JAR" -d "$WORK/classes" "${JAVA_FILES[@]}"

# 5. Convert bytecode to Dalvik Executable (classes.dex).
echo "==> Running d8..."
mapfile -t CLASS_FILES < <(find "$WORK/classes" -name '*.class' | sort)
"$D8" --min-api "$MIN_SDK" --lib "$PLATFORM_JAR" --output "$WORK/apk" "${CLASS_FILES[@]}"

# 6. Signing keystore.
KEYSTORE="${RUSTIFY_KEYSTORE:-$OUT_DIR/rustify-debug.jks}"
KS_PASS="${RUSTIFY_KEYSTORE_PASS:-rustify-android}"
KS_ALIAS="${RUSTIFY_KEY_ALIAS:-rustify}"
if [[ ! -f "$KEYSTORE" ]]; then
    echo "==> Generating local signing keystore at $KEYSTORE..."
    keytool -genkeypair -v \
        -keystore "$KEYSTORE" \
        -storepass "$KS_PASS" \
        -keypass "$KS_PASS" \
        -alias "$KS_ALIAS" \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=Rustify,O=Rustify,C=US" >/dev/null 2>&1
fi

package_apk() {
    local name="$1"; shift
    local unsigned="$WORK/unsigned-$name"
    local aligned="$WORK/aligned-$name"
    local final="$OUT_DIR/$name"
    cp "$WORK/base.apk" "$unsigned"
    (
        cd "$WORK/apk"
        zip -q -u "$unsigned" classes.dex
        for abi in "$@"; do
            zip -q -0 "$unsigned" "lib/$abi/librustify.so"
        done
    )
    # 7. Align uncompressed .so files to 16 KB page boundaries.
    "$ZIPALIGN" -f -P 16 4 "$unsigned" "$aligned"
    # 8. Sign with v1 (Android 6/7) + v2/v3 (Android 7 to newest) schemes.
    "$APKSIGNER" sign \
        --ks "$KEYSTORE" \
        --ks-key-alias "$KS_ALIAS" \
        --ks-pass "pass:$KS_PASS" \
        --key-pass "pass:$KS_PASS" \
        --v1-signing-enabled true \
        --v2-signing-enabled true \
        --v3-signing-enabled true \
        --out "$final" \
        "$aligned"
    "$ZIPALIGN" -c -P 16 4 "$final"
    "$APKSIGNER" verify --verbose "$final" | grep -E 'Verified using|Number of signers'
    ls -lh "$final"
}

# Universal APK with every requested ABI.
UNIVERSAL_APK="Rustify-android-${PROFILE}.apk"
echo "==> Packaging universal APK ($ABIS)..."
package_apk "$UNIVERSAL_APK" "${ABI_LIST[@]}"

# Smaller per-ABI APKs for users who know their device architecture.
if (( ${#ABI_LIST[@]} > 1 )); then
    for abi in "${ABI_LIST[@]}"; do
        SPLIT_APK="Rustify-android-${abi}-${PROFILE}.apk"
        echo "==> Packaging split APK for $abi..."
        package_apk "$SPLIT_APK" "$abi"
    done
fi

echo "==> Done. APKs are in $OUT_DIR"
