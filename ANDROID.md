# Android

Rustify builds as a native Android APK using a `NativeActivity`, `android-activity`,
`winit`, `wgpu` and an OpenSL ES audio backend (Android 6.0+, API 23).

## Requirements

- Android SDK with platform tools, build-tools, and a platform (API 37 by default)
- Android NDK (r27+ recommended for 16 KB page alignment)
- Rust targets: `aarch64-linux-android`, `armv7-linux-androideabi`
- `javac`, `keytool`, `zip`, `python3` (with Pillow or ImageMagick for launcher icons)

## Build the APK

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
./scripts/build-android.sh
```

The default build produces a size-optimized release build (thin LTO,
`opt-level=s`, single codegen unit) for each ABI and a universal APK:

```
target/android/Rustify-android-release.apk              # universal (arm64 + armv7)
target/android/Rustify-android-arm64-v8a-release.apk    # 64-bit ARM only
target/android/Rustify-android-armeabi-v7a-release.apk  # 32-bit ARM only
```

Install whichever APK matches the device. The universal APK works on any
supported ARM device; the split APKs are smaller.

Options:

```bash
./scripts/build-android.sh --debug                 # debug build
./scripts/build-android.sh --abis arm64-v8a,armeabi-v7a
./scripts/build-android.sh --abis x86_64 --out target/android-emulator  # emulator test build
./scripts/build-android.sh --out path/to/output
```

Set `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) to the SDK location if it is not
`~/Android/Sdk`. Override the signing key with `RUSTIFY_KEYSTORE`,
`RUSTIFY_KEYSTORE_PASS`, and `RUSTIFY_KEY_ALIAS`.

## Install

```bash
adb install -r target/android/Rustify-android-release.apk
```

## What the Android build includes

- Min SDK 23 (Android 6.0+, including Android 7), target/compile SDK 37 (Android 17)
- `arm64-v8a` (64-bit modern ARM) and `armeabi-v7a` (32-bit ARM) native
  libraries with 16 KB ELF alignment, packaged uncompressed for Android 15+
  devices; universal and per-ABI split APKs are generated from one build
- Vulkan renderer with OpenGL ES 3.1+ fallback for devices without Vulkan
  (both backends are tested on an Android x86_64 emulator and select an
  adapter at startup that supports vertex storage buffers)
- OpenSL ES audio output (no `libaaudio.so` dependency on Android 6/7)
- Edge-to-edge rendering with display cutout and gesture bar safe areas
- Spotify-style phone layout: bottom navigation, floating mini player,
  full-screen now playing sheet, compact library and track rows, stacked
  touch-friendly theme cards, and a rearranged Liquid Glass settings page
- Foreground media playback service and wake lock, plus system back gesture support
- Android system locale, clipboard, keyboard, and browser sign-in integration
