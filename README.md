<p align="center">
  <img src="assets/rustify_logo.png" width="104" alt="Rustify logo">
</p>

<h1 align="center">Rustify for Android</h1>

<p align="center">
  <strong>A native, touch-first Spotify client for Android phones, tablets, and emulators — written in Rust.</strong>
</p>

<p align="center">
  <a href="https://github.com/envyforyou/rustifydroid/releases/latest"><img src="https://img.shields.io/github/v/release/envyforyou/rustifydroid?style=flat-square&label=Android%20release" alt="Latest Android release"></a>
  <img src="https://img.shields.io/badge/Android-6.0%2B-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android 6.0 and newer">
  <img src="https://img.shields.io/badge/ABIs-ARM%20%7C%20x86-5A67D8?style=flat-square" alt="ARM and x86 Android ABIs">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/envyforyou/rustifydroid?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="#install">Download</a>
  &nbsp;·&nbsp;
  <a href="#build-for-android">Build</a>
  &nbsp;·&nbsp;
  <a href="ANDROID.md">Android build guide</a>
  &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

Rustify is an independent Android music app with its own Spotify sign-in, catalog,
streaming and playback engine. It does not need the official Spotify app installed.
Rustify is not affiliated with Spotify AB.

## Install

Download the [**latest universal APK**](https://github.com/envyforyou/rustifydroid/releases/latest/download/Rustify-android-release.apk).
It includes native libraries for `arm64-v8a`, `armeabi-v7a`, `x86_64`, and `x86`,
so one download works across the supported Android CPU architectures. The universal
APK is larger because it contains all four builds; smaller ABI-specific APKs are
also created by the build script for targeted testing. Releases publish the
universal APK.

Rustify supports Android 6.0 (API 23) and newer and requires an OpenGL ES 3.0-capable
device. After downloading, open the APK and approve installation if Android asks
to allow installs from that source.

## Made for Android

- Touch-oriented layouts adapt to phones, tablets, compact screens, and landscape.
- Android edge-to-edge rendering respects system bars, display cutouts, and gesture areas.
- Playback continues in an Android foreground service with lock-screen/media controls.
- System Back, browser sign-in, clipboard, keyboard, locale, and Android folder pickers
  use native platform integration.
- GPU rendering selects an appropriate Android graphics backend; release libraries
  are aligned for devices using 16 KB memory pages.

## Music features

- Browse and search Spotify's catalog, playlists, albums, artists, podcasts, and library.
- Stream and cache audio, save supported playlists for offline listening, and play local files.
- Queue, shuffle, repeat, autoplay, Spotify Connect, and playback transfer.
- Lyrics, equalizer and effects, loudness normalization, tempo/key controls, and song mixing.
- Themes, color palettes, and 39 interface languages.

## Android screenshots

Captured on an Android phone. Personal library and playback details are blurred.

<p align="center">
  <img src="docs/screenshots/android-home.png" width="240" alt="Rustify Home on Android">
  <img src="docs/screenshots/android-search.png" width="240" alt="Rustify Search on Android">
  <img src="docs/screenshots/android-settings.png" width="240" alt="Rustify Settings on Android">
</p>

## Build for Android

Install the Android SDK and NDK, Java tools, Python 3, and the four Rust Android
targets, then run the build script:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi \
  x86_64-linux-android i686-linux-android
./scripts/build-android.sh
```

By default, this creates `target/android/Rustify-android-release.apk` with all four
ABIs, plus smaller per-ABI APKs. Set `ANDROID_HOME` or `ANDROID_SDK_ROOT` if the SDK
is not in `~/Android/Sdk`. See [ANDROID.md](ANDROID.md) for SDK/NDK details,
debug builds, installation, and packaging notes.

Install a local build with:

```sh
adb install -r target/android/Rustify-android-release.apk
```

## Project layout

| Path | Android app role |
| --- | --- |
| `android/` | NativeActivity manifest, Java activity, and media playback service |
| `crates/rustify/` | Android entry point, touch UI, and platform bridge |
| `crates/rustify-core/` | Sign-in, Spotify API, catalog, cache, and downloads |
| `crates/rustify-player/` | Queue and playback coordination |
| `crates/rustify-audio/` | Audio decoding, effects, and Android output |
| `crates/rustify-proto/` | Spotify protocol and GraphQL definitions |
| `vendor/rust-glass/` | GPU-rendered interface framework |
| `scripts/build-android.sh` | Universal and ABI-specific APK packaging |

## Data and privacy

Sign-in and app settings are stored in the app's private Android data directory.
Spotify Connect shares playback state with Spotify while enabled; it can be turned
off in **Settings → Playback**. Rustify does not include telemetry. Keep account
tokens, device identifiers, and personal data out of issues and logs.

## Community and license

Rustify is free and open source under the [MIT license](LICENSE). Updates and
discussion: [Telegram — @rustify_official](https://t.me/rustify_official).

Some embedded third-party resources have separate terms; see
[`crates/rustify-core/src/playplay/data/NOTICE.md`](crates/rustify-core/src/playplay/data/NOTICE.md)
and [`crates/rustify-core/src/readings/data/NOTICE.md`](crates/rustify-core/src/readings/data/NOTICE.md).
