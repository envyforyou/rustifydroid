# Android release notes

Rustify is packaged as a native Android app for phones, tablets, and emulators.
Tagged releases provide one universal APK for all supported Android CPU
architectures. Local builds also produce smaller ABI-specific APKs for testing.

## Compatibility

- Android 6.0 (API 23) and newer
- OpenGL ES 3.0-capable devices
- `arm64-v8a`, `armeabi-v7a`, `x86_64`, and `x86`
- Native libraries aligned for Android's 16 KB page-size devices

The universal download is named `Rustify-android-release.apk` on the
[latest GitHub release](https://github.com/envyforyou/rustifydroid/releases/latest).

## Android experience

- Touch-first phone and tablet layouts with system inset and Back handling.
- Native Android sign-in, local music import, media session, and foreground
  playback service.
- Spotify catalog, streaming, playlists, library, offline listening, lyrics,
  equalizer, effects, and playback controls.

See [ANDROID.md](ANDROID.md) for build and install instructions.
