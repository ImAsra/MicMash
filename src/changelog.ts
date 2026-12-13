export const releases = [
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
