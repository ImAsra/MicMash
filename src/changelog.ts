export const releases = [
  { version: '0.6.0', changes: [
    'Linux can mirror the final mix to another virtual sink in Settings without changing system defaults.',
    'Windows x64 adds mic effects, VST3 controls, manual cable selection, audio sharing and signed update support.',
    'Windows and Linux now share one version number and release history.',
  ] },
  { version: '0.5.2', changes: [
    'Discord replacing its microphone stream mid-call no longer triggers another join sound.',
    'MicMash waits for two consecutive checks without Discord capture before it can play the join sound again.',
    'Connecting or disconnecting audio devices pauses join sounds for 20 seconds while audio routing settles. Quick rejoins may be silent.',
  ] },
  { version: '0.5.1', changes: [
    'Check for updates now shows the available version and waits for your approval before downloading.',
    'Expand What’s new in Settings to read the upcoming changelog before installing.',
    'Choose Update & restart to download the displayed version, verify its signature, install it and relaunch MicMash.',
    'Optional startup checks now show a notice in the header. They never install updates automatically.',
    'Right-click the tray icon and choose Restart to relaunch MicMash without updating.',
  ] },
  { version: '0.5.0', changes: [
    'Build voices with 23 sliders, ten factory voices and a Normal reset that keeps your plugins intact.',
    'Monitor your voice privately through headphones before sending it to chat.',
    'Load native Linux VST3 and LV2 effects from standard or custom folders and reorder up to 16 plugins.',
    'Save independent plugin settings with each voice. Share codes include built-in effects only.',
    'Layer clips, including repeated plays of the same card, and stop them together.',
    'Find Signal at the bottom of Microphone. Voice changer now has its own tab.',
    'Automatic updates are off by default. Check for updates in Settings or opt in there.',
    'Restarting MicMash during an existing Discord call no longer replays your join sound.',
  ] },
  { version: '0.4.2', changes: [
    'Check for signed AppImage updates from Settings and see when an update is ready to use.',
    'Read the release changelog in Settings, including while offline.',
  ] },
  { version: '0.4.1', changes: [
    'Added signed automatic updates and Linux AppImages for x86-64 and ARM64.',
    'Show the running version in the header and toggle unity bypass from the Signal tab.',
    'Check required mic plugins and shortcut dependencies and offer a copyable install command.',
  ] },
  { version: '0.3.0', changes: [
    'Added signal meters, virtual mix sample-rate selection, and mic resampler controls.',
    'Added startup dependency checks and corrected the shared-audio volume curve.',
  ] },
  { version: '0.2.0', changes: [
    'Initial release with a clip library, private preview, mic effects and profiles, and app audio sharing.',
  ] },
]
