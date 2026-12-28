# Android build and install guide

Rustify is built and packaged as a native Android app. The Java `NativeActivity`
shell hosts the Rust UI and playback engine; a Java foreground service supplies
Android media-session and notification controls.

## Supported devices

- Android 6.0 (API 23) or newer
- OpenGL ES 3.0-capable graphics hardware
- `arm64-v8a` and `armeabi-v7a` phones/tablets
- `x86_64` and `x86` Android emulators and devices

The universal APK contains all four native architectures. Its larger file size is
the tradeoff for installing the same APK across those ABIs. The build also creates
smaller, single-ABI APKs for testing or distribution where the target architecture
is known.

## Build requirements

- Android SDK command-line tools, platform tools, build-tools, and an Android platform
- Android NDK with Android 15+ 16 KB page-size support (NDK r28 or newer recommended)
- Rust targets: `aarch64-linux-android`, `armv7-linux-androideabi`,
  `x86_64-linux-android`, and `i686-linux-android`
- Java compiler, `keytool`, `zip`, and Python 3
- Pillow for launcher icon generation, or ImageMagick as a fallback

The build script uses the newest installed Android platform and build-tools unless
`ANDROID_PLATFORM_JAR` or `ANDROID_BUILD_TOOLS` is set. The package targets API 37
by default; override that with `ANDROID_TARGET_SDK`.

## Build the universal APK

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi \
  x86_64-linux-android i686-linux-android
./scripts/build-android.sh
```

Default release outputs:

```text
target/android/Rustify-android-release.apk              # all four ABIs
target/android/Rustify-android-arm64-v8a-release.apk   # arm64-v8a
target/android/Rustify-android-armeabi-v7a-release.apk # armeabi-v7a
target/android/Rustify-android-x86_64-release.apk      # x86_64
target/android/Rustify-android-x86-release.apk         # x86
```

The release build uses size-focused optimization, thin LTO, a single codegen unit,
and stripped symbols. Native libraries use 16 KB ELF page alignment and are
packaged uncompressed with matching APK alignment.

Options:

```sh
./scripts/build-android.sh --debug
./scripts/build-android.sh --abis arm64-v8a
./scripts/build-android.sh --abis x86_64 --out target/android-emulator
./scripts/build-android.sh --out path/to/output
```

Set `ANDROID_HOME` or `ANDROID_SDK_ROOT` if the SDK is not under `~/Android/Sdk`.
The generated local APK is signed with a local development keystore by default.
Set `RUSTIFY_KEYSTORE`, `RUSTIFY_KEYSTORE_PASS`, and `RUSTIFY_KEY_ALIAS` to use
another signing key.

## Install and launch

On a connected device or emulator with USB debugging enabled:

```sh
adb install -r target/android/Rustify-android-release.apk
```

For a downloaded APK, Android may require enabling **Allow apps from this source**
for the browser or file manager used to open it. Download the [latest universal APK](https://github.com/envyforyou/rustifydroid/releases/latest/download/Rustify-android-release.apk)
for a single install across the supported architectures.

## Android-specific behavior

- `android/src/io/github/envyforyou/rustifydroid/MainActivity.java` hosts the native
  Rust activity and bridges Android system features through JNI.
- `PlaybackService.java` keeps audio playback active in the background and exposes
  media-session controls and a playback notification.
- The Rust UI adjusts to phone/tablet size, orientation, display cutouts, system bars,
  soft keyboard, and Android Back navigation.
- Local music is selected through Android's Storage Access Framework; the app imports
  selected files into its private storage.
- Media playback uses Android-native audio output and does not rely on external
  audio-server packages or a separate player application.

The Android CI workflow builds the four-ABI universal APK and checks its native
library entries. Tag builds publish the universal APK; local builds also produce
the ABI-specific APKs described above.

## In-app updates and release signing

The app checks the latest release from `envyforyou/rustifydroid`, verifies the
APK's SHA-256 digest, and hands the verified APK to Android's package installer.
Android may first ask the user to allow Rustify to install apps from this source;
the user then returns to Rustify and taps **Install** again.

Tag releases require the repository Actions secrets
`RUSTIFY_RELEASE_KEYSTORE_BASE64` (the base64-encoded JKS file) and
`RUSTIFY_RELEASE_KEYSTORE_PASS`. Keep this signing key for every release: Android
will reject updates signed with a different key. APKs published before a stable
release key was configured can only be updated with their original signing key;
if that key is unavailable, installing a newly signed APK may require removing
the old app first, which removes its private app data.
