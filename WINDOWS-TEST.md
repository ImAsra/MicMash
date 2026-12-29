# MicMash Windows x64 local preview

Use the Windows x64 installer built from the same revision as the Linux AppImages. Confirm the header and installer version match.

1. Mount the FullTest ISO on the test VM, run MicMash-Setup-x64.exe and use the bundled VB-CABLE setup if prompted. Reboot after driver installation. Check your Windows defaults before opening Discord.
2. Select the Clips folder on the ISO and a physical headphone output. Set Discord Web's microphone to CABLE Output and use Studio if available. Keep Discord playback on headphones.
3. With passthrough off, send Tone at low volume. Discord should receive the clip. Verify the Microphone tab shows a flat meter.
4. Choose a real microphone. In Microphone or Voice changer, select headphones and start Monitor voice. Speak quietly. Your voice should be audible locally and absent from CABLE Output. The privacy control only affects MicMash's route. Apps capturing the physical mic directly can still hear it.
5. Compare Normal, Android and Deep narrator. Save a voice, copy its code and reimport it. Test the gate and output gain in Microphone. Apply changes, enable passthrough and apply again. Stop monitoring. Check Discord receives the processed voice alongside an unchanged clip.
6. Restart MicMash and check the saved settings. Try unplugging and reconnecting headphones during private monitoring. Verify that mic audio stays out of the cable until monitoring stops.

No live Windows or Discord tests have been performed on this particular build. DSP tests use synthetic mono input. Pitch shifting can introduce artifacts. The Windows preview does not load external plugins or Linux audio services. RNNoise processing is built in.

## Testing without a microphone

In Microphone or Voice changer, choose **Monitor source → Test tone**. Set a low headphone volume, press **Start test** and move Tone pitch between 50 and 2000 Hz. Check the meter, EQ and pitch effects. Stop the test and try **Loop audio file** with a voice recording of up to five minutes. Audio is decoded locally.

For a VM without headphones, select **Test output → VB-CABLE · voice chat**, then **Send test to cable**. Check Discord Web's microphone test outside a call. Stop the test to restore the saved mic route. Test output resets to private.

## Driver reinstall

Verify both a clean install and a reinstall after removing VB-CABLE. Setup should offer the vendor installer in both cases. If Windows has a driver entry, the default is No. After driver removal, restart the VM before reinstalling. The Start menu entry **MicMash - VB-CABLE Setup** opens VB-Audio's tool without reinstalling MicMash. If the driver was already present, verify uninstall leaves it alone.


## One integrated Windows 11 test

1. Open Discord Web outside a call. Keep speaker volume low. Use CABLE Output for the microphone and a separate Windows playback device for speakers. A VM with only VB-CABLE needs a second playback device for the sharing test.
2. Select Loop audio file and load Clips/NoisySpeech.wav from the ISO. Send test to cable. Compare Noise cleanup on and off during the pauses. Disable cleanup for tone tests because tones can be suppressed.
3. While speech loops, play Tone.wav on repeat in a separate media player through normal speakers. In Audio sharing select that player. Verify Discord hears both sources. Change voice pitch, EQ and mic gain. Only the speech should change. Send two library clips rapidly and check they overlap.
4. Mute shared audio, unmute, adjust its volume and stop sharing. Only the player should change. Restart playback and check Entire system. Confirm the call never echoes. Stop sharing and stop the simulator.
5. Assign a shortcut, minimize to tray, focus another app and trigger it once. Expect one clip. Try saving a voice preset and restarting MicMash. Check that sharing and test transmission remain off.
6. If desktop Discord is available, set a join clip, save and join a call. Check it plays once. Restart MicMash and reconnect an audio device during that call. Neither should replay it. Skip this step on Discord Web.
7. Save the MicMash debug log and note any unexpected behavior before uninstalling.

## Signed upgrade test after the next release

Install this preview manually. Verify startup checks default to off. Save a preset and note the current cable and default devices. With a newer signed Windows release on GitHub, check for updates and expand the changelog. Confirm nothing downloads until Update & restart. Accept UAC. Expect one relaunch, a newer header version, no driver prompt, unchanged audio defaults and the saved preset. Check again to confirm the installed release is current.

## Manual routing and Windows effects

In Settings → Cable wizard, check the free Hi-Fi Cable and paid A+B or C+D instructions. Choose a spare installed cable, click Use cable and save settings. Select its matching recording endpoint in Discord. For Hi-Fi Cable match both Windows sample rates. Check the original cable receives no clips and normal Windows defaults are unchanged.

In Voice changer, add a trusted x64 VST3 file or .vst3 bundle. Use NoisySpeech.wav in private monitoring. Change an exposed parameter, compare bypass and 0/100% mix, save a voice, remove the effect and recall the preset. Listen for interruptions during edits. Library clips should stay dry. If the plugin fails or goes silent, bypass it and check the debug log.

## Automated checks

Run npm test for setup, releases, meters and Rust audio regressions. Requires Node 24+, Python 3, Rust and platform build dependencies. Run npm run test:browser for the mock Windows UI suite in Firefox. On Windows run npm ci, npm run build and cargo test --locked --manifest-path src-tauri/Cargo.toml -- windows_ test_input join_sound for native audio regressions without live Discord or hardware. The Windows GitHub Actions job runs these native tests. Real third-party effects and end-to-end driver routing still need VM checks.

On the final installer page confirm Open MicMash is checked. Click Finish and verify one window opens. Repeat with the box cleared and verify the app stays closed.

## Installation while running

Leave the installed app in the tray and start setup. After Welcome, check that Next is blocked while MicMash runs. Choose Quit MicMash. Older versions can require a second confirmation. Choose No to test manual tray exit. Finish with Open MicMash checked, then launch setup again. This time Quit MicMash should exit the new version without a force prompt. Cancel setup. With MicMash closed the page should be skipped.
