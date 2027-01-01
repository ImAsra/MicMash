# MicMash

A soundboard and microphone processor for Discord, games, and voice chat. Clips and shared audio bypass microphone effects. Built with Rust, Tauri, React, TypeScript, and Vite.

![MicMash clip library](docs/preview.png)

![Microphone effects and post-effects input level](docs/microphone.png)

**Linux is the primary platform.** The [Windows x64 preview](#local-windows-x64-preview) has had limited VM testing. No public Windows installer is available yet.

## Download the Linux AppImage

Download the AppImage matching your architecture (amd64 or arm64) from the [latest MicMash release](https://github.com/ImAsra/MicMash/releases/latest) for Linux. In your file manager, enable **Allow executing file as program**, then double-click the AppImage. From a terminal in your download folder, you can also run:

~~~sh
chmod +x MicMash_0.6.0_amd64.AppImage
./MicMash_0.6.0_amd64.AppImage
~~~

Use the filename of the version you downloaded. The AppImage uses the host audio stack and FFmpeg described below. In **Settings → Updates**, choose **Check for updates** to see whether a newer version is available. You can enable **Check for updates on startup** to see a notice in the header. Both checks fetch only release information. Expand **What’s new** to read the upcoming changelog before installing. Select **Update & restart** to download the displayed version, verify its signature, install it and restart MicMash. Save pending edits first. Keep the file in a writable folder. To restart without updating, right-click the tray icon and select **Restart**. Builds through 0.3.0 need one manual upgrade. The update feed becomes available to users when the repository is public.

## Build and install from source on Linux

You need a Rust toolchain, Node.js 22.18 or newer, npm, GTK 3 and WebKitGTK 4.1 development libraries, and an AppIndicator-compatible tray library. For audio, install PipeWire with its PulseAudio compatibility server, `pactl`, `paplay`, and FFmpeg. Mic noise cleanup requires the [RNNoise LADSPA plugin](https://github.com/werman/noise-suppression-for-voice) and PipeWire filter-chain support. The compressor, gate, de-esser, and limiter also require the LSP LV2 plugins and PipeWire LV2 filter-graph support. Arch packages include `base-devel`, `webkit2gtk-4.1`, `libappindicator`, `libpulse`, `pipewire-pulse`, `ffmpeg`, `lsp-plugins-lv2`, and `noise-suppression-for-voice`.

```sh
bash install.sh
```

This builds the app with npm and Cargo and adds an application-menu entry for your user. For development, run `npm ci` and then `npm run tauri:dev`.

## Build an AppImage

Run `npm ci` and `npm run tauri:build` on Linux. The AppImage is written to `src-tauri/target/release/bundle/appimage/`. It requires the host audio stack and FFmpeg listed above.

## Publishing signed Linux and Windows updates

The Windows installer includes the unmodified standard [VB-CABLE](https://www.vb-cable.com/) package developed by VB-Audio. VB-CABLE is donationware. If you find it useful, [donate or purchase a license](https://shop.vb-audio.com/en/win-apps/11-vb-cable.html). Keep the attribution and support link visible in redistributed installers. Review [VB-Audio’s distribution conditions](https://vb-audio.com/Services/licensing.htm) and [section 3.4 of its terms](https://shop.vb-audio.com/en/content/3-Terms-of-use) for professional deployments.

Add the new release notes to src/changelog.ts and keep at least the two preceding releases. Set the same version in package.json, the npm lockfile, Cargo.toml, Cargo.lock, and tauri.conf.json. Push the matching v-prefixed tag. GitHub Actions builds on native x86-64 and ARM64 Ubuntu runners, signs each AppImage with the repository secret TAURI_SIGNING_PRIVATE_KEY, and cross-compiles the offline Windows x64 installer. The workflow signs the installer with the same secret and binds the signature to the version. Publishing waits for all three builds and includes the signatures, release notes and latest.json. Tauri signatures verify in-app updates. Windows Authenticode signing is separate. Back up the signing key privately so future releases can update existing installations.

## Use

- In **Settings**, choose a clip folder and optionally choose your input and headphone devices. Subfolders are scanned.
- Select **MicMash** in your voice app. Click a card to send it into the virtual mic. Clips overlap, including repeated plays of the same card. **Stop all clip audio** stops them together. Right-click a card and choose **Preview privately** to play only through your local output. The keyboard context menu also works with **Shift+F10**. **Hear sent clips** controls whether you also monitor clips you send.
- In **Shortcuts**, assign your own keys or key combinations to clips. Shortcuts work while the app has focus, and **Esc** stops playback.
- In **Microphone**, select the input, drag the cutoff in the Input sensitivity bar, and watch the live post-effects peak level on that same bar. Save named profiles to recall settings for different rooms or calls. The chain supports low cut, RNNoise, three parametric EQ bands, de-esser, gate, compressor, output gain, and limiter. Changes take effect when you click **Apply changes**. Enable **Bypass mic filters** for dry mic passthrough while keeping the saved effect settings. Output gain still applies, and 0 dB leaves the level unchanged. Clip playback bypasses the mic chain and uses floating-point audio after decoding. Discord's **Studio** profile lets the combined input bypass Discord's effects too.
- On Linux, **Share audio** sends a currently playing app or **Entire system** into the outgoing mix while keeping its normal local playback. Start playback first so an app appears. Entire system shares eligible playback streams and excludes Discord, soundboard playback, and internal audio routes to avoid feedback. Shared audio bypasses mic effects. Sharing starts off after each launch.
- Right-click a clip to change its saved volume. The master clip volume still applies. Select one of ten themes in **Settings**.
- By default, the window close button hides the app to the tray and keeps the mix active. Turn off **Close button hides to tray** in Settings if the close button should quit. Left-click the tray icon to show or hide the window. Right-click for the tray menu. Turn on startup in Settings to start hidden at login.

On Linux, background shortcuts use the XDG GlobalShortcuts portal with Python 3, dbus-python, PyGObject, and libxkbcommon. Save a binding and approve the desktop shortcut request if prompted. The Shortcuts dialog shows the desktop-assigned triggers. On desktops without a compatible portal, shortcuts work in the focused MicMash window.

### Manual audio routing on Linux

Open **Settings → Manual audio routing**. Choose an existing virtual sink, save and select its monitor as the input in your recording app. Discord can still use MicMash. The mirror carries the processed mic, dry clips and shared apps. Private previews stay on headphones. Keep the destination separate from your system default, headphones and any path that feeds your mic. If the destination disappears, the mirror stops and retries when it returns. Choose **Off** to remove only the mirror.

## Voice changer

In **Voice changer**, load a factory voice or enable the changer and tune the pitch, formants, filters, and chorus. Select **Apply changes** to activate the sound. Mic filter bypass also bypasses the changer. Pitch shifting uses the Rubber Band LADSPA plugin. Chorus uses LSP LV2. Automatic pitch correction uses the x42 FAT1 LV2 plugin. On Arch, install `rubberband-ladspa`, `lsp-plugins-lv2`, and `x42-plugins-lv2`.

Select your headphones and choose **Monitor voice** to audition unsaved edits. During monitoring the processed mic feeds the selected output only. Apps capturing the physical mic directly can still hear it. Use **Apply changes** to save the settings you like, then **Stop monitoring** to return the saved mic setup to chat.

Try Android for ring modulation, Hard tune for pitch correction, or Cathedral for reverb. Turn up the mix for each effect to unlock its additional controls. High-quality R3 pitch shifting adds latency.

Under **Save or share a voice**, name and save a voice to recall it on this device. **Copy voice preset** creates a portable code. Paste it on another device, choose **Import voice**, then apply or save it. Presets contain only voice settings.

### Custom Linux plugins

Install Carla and the PipeWire JACK provider (on Arch, `sudo pacman -S --needed carla pipewire-jack`). Open **Voice changer → Add plugin**. Search standard VST3 and LV2 folders or choose **Add folder** to include your own trusted plugin bundles. Select a bundle to discover its mono and stereo audio effects. Plugins run in a separate process with your user permissions.

Drag effects into order or use the arrows. Start **Monitor voice** or apply your changes to load the rack. **Editor** opens the plugin interface when available and **Parameters** opens Carla’s controls. Save editor settings before changing order. Mic profiles store rack order, bypass and mix. Plugin state files are local to the device and shared by profiles referencing the same rack slots. **Save voice** snapshots the active VST3 and LV2 settings along with plugin order, mix and bypass. Apply or monitor a new chain before saving. Loading a saved voice restores a separate working copy, even when two voices use the same plugin. Apply changes to send it to chat. Factory voices, old presets and share codes change only built-in voice controls. Plugin snapshots stay on this device.

## Signal monitoring on Linux

Open **Microphone** and scroll to **Signal** to see sample peak, RMS, digital headroom, and negotiated formats for the mic input, MicMash virtual microphone, and default speaker output. Hardware PCM details appear when ALSA exposes them. The meters operate while the panel is open. Unity bypass applies zero mic gain and a copy-only filter graph. Set the virtual mix rate from 8,000 to 192,000 Hz and adjust PipeWire mic resampler quality from 0 to 14. Changing the mix rate reconnects the virtual devices. The desktop graph, hardware, and Discord can use other rates.

## Troubleshooting audio sharing

At startup, MicMash checks for audio tools and plugins. If something is missing, the dependency dialog offers a package command to copy on supported distributions.

If music sounds distant in Discord, select **MicMash** as the microphone and **Studio** as the input profile. In **Share audio**, select the playing music app and start at **100%** for unity gain. Temporarily disable mic passthrough while the music plays. If the listener still hears the track, the digital share is reaching the call. If it disappears, check the selected app and route before raising the volume.

Open **Settings → Diagnostics → Open debug log** to inspect share selections, requested volume, and routing errors. The log describes local routing. It cannot measure what a listener receives after Discord processes the mix.

## Test

```sh
npm ci
npm test
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

On Linux with a live PipeWire session and the required plugins installed, run `cargo test --locked --manifest-path src-tauri/Cargo.toml -- --include-ignored --test-threads=1` to validate the full mic graph and measure output-gain changes against isolated test devices. The live sharing test checks that a selected app keeps playing locally, feeds the mix, and disconnects when sharing stops. Unit tests cover the share-volume gain curve and mic slider mappings.

`npm test` runs JavaScript tests and a focused Rust audio suite. Coverage includes cable selection, gate timing at 44.1, 48 and 96 kHz, noise cleanup, meter behavior, installer prompts and release manifests. Use `npm run test:unit` for JavaScript alone or `npm run test:audio` for the focused Rust suite. See the [Windows test checklist](WINDOWS-TEST.md) for live driver and Discord checks.

With Firefox installed, run `npm run test:browser` to test whole-card Send and the right-click Preview menu in a headless browser.

## License

GNU General Public License, version 3 only. See [LICENSE](LICENSE).

## Local Windows x64 preview

Linux remains the primary platform. This experimental Windows build supports the clip library, overlapping playback, private previews, per-clip volume, tray controls, global shortcuts and optional microphone passthrough. It uses native Windows audio through CPAL and Rodio. The Windows capture path includes gain, low cut, parametric EQ, gate, de-esser, compression, limiting and built-in voice presets. Clips bypass the mic processor. Choose headphones in Microphone or Voice changer and select **Monitor voice** for private edits. Apply changes to save, then stop monitoring to restore the saved route. Windows uses a delay-based pitch shifter and monophonic pitch correction. Noise cleanup uses nnnoiseless locally on the mic, including simulated speech. The Signal panel reports device peaks and formats. Change hardware formats in Windows Sound. External plugin hosting, R3 pitch processing, and formant preservation remain unavailable.

For app sharing use Windows 11 and start playback on a normal output before selecting a player. Entire system combines eligible active playback sessions. MicMash excludes itself, desktop Discord and applications detected recording the cable. Browser capture can include multiple tabs. Use a different browser or player for music and keep Discord Web separate. Sharing and clips bypass all microphone processing. The optional join sound detects desktop Discord opening the cable, so it cannot identify web calls or reliably distinguish microphone tests from joins.

### Windows updates

Install this build manually once if your preview has no Updates section. In Settings, check for updates, review the release notes and click **Update & restart** when ready. Startup checks are off by default. Allow the Windows elevation prompt. The offline installer replaces MicMash and skips VB-CABLE setup during updates. Your preferences and clips stay in place. The update feed requires a newer release with a signed windows-x86_64 entry.

### Install the local preview offline

The local x64 installer includes Microsoft WebView2 and the standard VB-CABLE package. Additional cables are optional and installed separately.

1. Run `MicMash-Setup-x64.exe` on Windows 10 or 11 x64 and approve elevation. If MicMash is running, save any edits and choose **Quit MicMash**. Older builds may require quitting from the tray.
2. If you already have a working cable, choose **No** when offered driver setup. Otherwise choose **Install Driver** in VB-Audio’s installer and restart Windows. You can reopen **MicMash - VB-CABLE Setup** from Start.
3. Leave **Open MicMash** checked and click **Finish** to launch. Check that Windows still uses your usual speakers and physical microphone as defaults.

### Settings → Cable wizard

Other apps listening to a cable can hear everything sent through it. If an existing cable is in use, choose a spare one to keep the two mixes separate.

| Cable | Setup |
| --- | --- |
| [Standard VB-CABLE](https://vb-audio.com/Cable/) | Donationware. Choose **Automatic** for the standard cable. |
| [Hi-Fi Cable](https://vb-audio.com/Cable/) | Free for end users. Install manually and set both ends to the same sample rate, preferably 48 kHz. |
| [A+B](https://shop.vb-audio.com/en/win-apps/12-vb-cable-ab.html) or [C+D](https://shop.vb-audio.com/en/win-apps/24-vb-cable-cd.html) | Optional paid pairs. Purchase and install through VB-Audio, restart Windows, then return to **Settings → Cable wizard**. |

1. Click **Refresh devices**, select the installed playback endpoint and click **Use cable**.
2. Select your headphones and clips folder. To include your voice, enable **Send microphone to voice chat** and select your physical mic. Click **Save settings**.
3. In Discord, choose the matching recording endpoint as your microphone. For example, pair **CABLE-A Input** in MicMash with **CABLE-A Output** in Discord. Select **Studio** if available and keep your headphones as the speaker.

To stop using MicMash, switch Discord back to the physical microphone. Quit from the tray before uninstalling. Setup keeps shared WebView2 and pre-existing cable installations. When setup detected a new driver after launching the bundled installer, uninstall offers to open VB-CABLE setup for removal. Keep it if another application uses it. MicMash does not change Windows defaults itself or delete personal clips.

[VB-CABLE](https://www.vb-cable.com/) is separate donationware from VB-Audio. All contributions are welcome. See [VB-Audio licensing](https://vb-audio.com/Services/licensing.htm) for professional deployment conditions. Microsoft WebView2 is a separate Microsoft component.

### Build the offline installer from Linux

Install the Rust x86_64-pc-windows-gnu target, MinGW-w64, NSIS 3.11 or newer, curl, unzip, 7z, Python 3.11+, Node and npm. Run `npm ci`, then `npm run windows:build`. The build fetches pinned vendor files and Cargo dependencies on the build computer. No downloads are required on the installation computer. Output goes to `target-windows/MicMash-Setup-x64.exe`. The verification script checks the packaged x64 binaries and compares the embedded runtime and driver package with the build inputs.

Before distributing, test a clean offline Windows machine and a machine with an existing cable. Check default audio devices before and after install, reboot, mic passthrough, Discord playback, preview isolation and uninstall. Windows kernel drivers cannot be validated in Wine.
