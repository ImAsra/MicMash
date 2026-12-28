#!/usr/bin/env bash
# Build on Linux with MinGW, NSIS 3.11+, Rust windows-gnu target, curl and unzip.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target-windows"
dir="$CARGO_TARGET_DIR/offline"
bin="$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release"
mkdir -p "$dir"
if [[ -x "$dir/usr/bin/makensis" ]]; then
  export NSISDIR="$dir/usr/share/nsis"
  export PATH="$dir/usr/bin:$PATH"
fi
command -v makensis >/dev/null
fetch() {
  local name=$1 url=$2 hash=$3
  if [[ ! -s "$dir/$name" ]]; then
    curl -fLS --retry 3 "$url" -o "$dir/$name.part"
    mv "$dir/$name.part" "$dir/$name"
  fi
  echo "$hash  $dir/$name" | sha256sum --check
}
fetch cable.zip https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90
fetch webview.exe https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/dce095bb-66f3-4fd6-b0f0-fe4592ee7bc4/MicrosoftEdgeWebView2RuntimeInstallerX64.exe 3676000d661ef2532b384d985c4e508862f3f7c0426a9e7c66895c28d9f0c8ac
unzip -oq "$dir/cable.zip" -d "$dir/cable"
unzip -Z1 "$dir/cable.zip" | while read -r name; do
  printf 'Delete "$INSTDIR\\VB-CABLE\\%s"\n' "$name"
done > "$dir/remove-cable-files.nsh"
npm run build
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --locked --manifest-path src-tauri/Cargo.toml --release --target x86_64-pc-windows-gnu --features tauri/custom-protocol
test -s "$bin/WebView2Loader.dll"
x86_64-w64-mingw32-gcc -municode -O2 -Wall -Wextra -Werror -o "$dir/preflight.exe" packaging/windows/preflight.c
makensis -V3 -DROOT="$PWD" -DBIN="$bin" -DVERSION="$(node -p "require('./package.json').version")" packaging/windows/setup.nsi
7z t "$CARGO_TARGET_DIR/MicMash-Setup-x64.exe"
python3 scripts/check-windows-package.py
