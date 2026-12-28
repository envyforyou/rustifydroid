# Contributing to Rustify for Android

Rustify targets Android phones, tablets, and emulators. Its app crate is built for
Android targets; check changes on an emulator or device as well as running any
relevant host-side tests for platform-independent crates.

## Android development setup

Install Rust 1.90 or newer, Android SDK command-line tools, Android NDK, Java tools,
Python 3, and the Android Rust targets:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi \
  x86_64-linux-android i686-linux-android
./scripts/build-android.sh
```

See [ANDROID.md](ANDROID.md) for detailed requirements, output APKs, and device
installation steps. The **Android Test** workflow builds the universal APK and
checks that it contains all four supported ABIs. For UI, audio, lifecycle, or
performance changes, also try the app on a real device or Android emulator when
possible.

## Project map

| Path | Contents |
| --- | --- |
| `android/` | Android manifest, NativeActivity shell, and foreground playback service |
| `crates/rustify/` | Android entry point, app UI, and JNI/platform integration |
| `crates/rustify-player/` | Playback state, queue, and controls |
| `crates/rustify-audio/` | Decoding, audio output, and effects |
| `crates/rustify-core/` | Authentication, Spotify requests, catalog, and cache |
| `crates/rustify-proto/` | Spotify protocol and GraphQL definitions |
| `vendor/rust-glass/` | GPU-rendered UI framework |
| `themes/` | Built-in and community color themes |

Please add a focused test for behavior a change introduces or fixes. Keep tokens,
account names, and device identifiers out of issues and logs. New app text needs a
translation in every file under `crates/rustify/src/i18n`.

For a theme or color theme, read [themes/AGENTS.md](themes/AGENTS.md). Review theme
changes on both a phone-sized screen and a tablet-sized screen where practical.

## Pull requests

- Keep changes focused and explain the Android behavior they affect.
- Include device/emulator details for platform-specific issues (Android version,
  ABI, and phone/tablet form factor); never include personal data or tokens.
- Report the Android build or device checks you ran, and mention anything you could
  not test.

Rustify is maintained by [Davidonchik](https://github.com/Davidonchik). Ask before
publishing code or content on behalf of another contributor.
