# MicMash

A soundboard for Discord, games, and other PipeWire voice apps. Built with Rust, Tauri, React, TypeScript, and Vite.

![MicMash clip library](docs/preview.png)

![Microphone effects and post-effects input level](docs/microphone.png)

**Linux is the supported platform.** Windows code is experimental and untested on Windows. No Windows package has been released.

## Download the Linux AppImage

Download the amd64 AppImage from the [latest MicMash release](https://github.com/ImAsra/MicMash/releases/latest) for an x86-64 Linux system. In your file manager, enable **Allow executing file as program**, then double-click the AppImage. From a terminal in your download folder, you can also run:

~~~sh
chmod +x MicMash_0.2.0_amd64.AppImage
./MicMash_0.2.0_amd64.AppImage
~~~

Use the filename of the version you downloaded. The AppImage uses the host audio stack and FFmpeg described below. To update manually, quit MicMash and launch the new AppImage. If you use start at login and changed the AppImage path, turn start at login off and back on in the new version.

## Build and install from source on Linux

You need a Rust toolchain, Node.js 22.18 or newer, npm, GTK 3 and WebKitGTK 4.1 development libraries, and an AppIndicator-compatible tray library. For audio, install PipeWire with its PulseAudio compatibility server, `pactl`, `paplay`, and FFmpeg. Optional mic noise cleanup requires the [RNNoise LADSPA plugin](https://github.com/werman/noise-suppression-for-voice) and PipeWire filter-chain support. The compressor, gate, de-esser, and limiter also require the LSP LV2 plugins and PipeWire LV2 filter-graph support. Arch packages include `base-devel`, `webkit2gtk-4.1`, `libappindicator`, `libpulse`, `pipewire-pulse`, `ffmpeg`, `lsp-plugins-lv2`, and, for noise cleanup, `noise-suppression-for-voice`.

```sh
bash install.sh
```

This builds the app with npm and Cargo and adds an application-menu entry for your user. For development, run `npm ci` and then `npm run tauri dev`.

## Build an AppImage

Run `npm ci` and `npm run tauri:build` on Linux. The AppImage is written to `src-tauri/target/release/bundle/appimage/`. It requires the host audio stack and FFmpeg listed above.

## Use

- In **Settings**, choose a clip folder and optionally choose your input and headphone devices. Subfolders are scanned.
- Select **MicMash** in your voice app. Click anywhere on a clip card to send it into that virtual mic. Right-click a card and choose **Preview privately** to play only through your local output. The keyboard context menu also works with **Shift+F10**. **Hear sent clips** controls whether you also monitor clips you send.
- In **Shortcuts**, assign your own keys or key combinations to clips. Shortcuts work while the app has focus, and **Esc** stops playback.
- In **Microphone**, select the input, drag the cutoff in the Input sensitivity bar, and watch the live post-effects peak level on that same bar. Save named profiles to recall settings for different rooms or calls. The chain supports low cut, RNNoise, three parametric EQ bands, de-esser, gate, compressor, output gain, and limiter. Changes take effect when you click **Apply changes**. Enable **Bypass mic filters** for dry mic passthrough while keeping the saved effect settings. Output gain still applies, and 0 dB leaves the level unchanged. Clip playback bypasses the mic chain and uses floating-point audio after decoding. Discord's **Studio** profile lets the combined input bypass Discord's effects too.
- On Linux, **Share audio** sends a currently playing app or **Entire system** into the outgoing mix while keeping its normal local playback. Start playback first so an app appears. Entire system shares eligible playback streams and excludes Discord, soundboard playback, and internal audio routes to avoid feedback. Shared audio bypasses mic effects. Sharing starts off after each launch.
- Right-click a clip to change its saved volume. The master clip volume still applies. Select one of ten themes in **Settings**.
- By default, the window close button hides the app to the tray and keeps the mix active. Turn off **Close button hides to tray** in Settings if the close button should quit. Left-click the tray icon to show or hide the window. Right-click for the tray menu. Turn on startup in Settings to start hidden at login.

## Test

```sh
npm ci
npm test
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

On Linux with a live PipeWire session and the optional plugins installed, run `cargo test --locked --manifest-path src-tauri/Cargo.toml -- --include-ignored` to validate the full mic graph and measure output-gain changes against isolated test devices. Unit tests check that every mic slider updates its graph control.

The npm tests cover filtering and shortcut labels. Rust tests verify that private preview never targets the voice-chat mixer and that monitoring a sent clip is optional.

With Firefox installed, run `npm run test:browser` to test whole-card Send and the right-click Preview menu in a headless browser.

## License

GNU General Public License, version 3 only. See [LICENSE](LICENSE).

On Linux, background shortcuts use the XDG GlobalShortcuts portal with Python 3, dbus-python, PyGObject, and libxkbcommon. Save a binding and approve the desktop shortcut request if prompted. The Shortcuts dialog shows the desktop-assigned triggers. On desktops without a compatible portal, shortcuts work in the focused MicMash window.
