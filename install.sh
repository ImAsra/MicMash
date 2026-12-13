#!/usr/bin/env bash
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
cd "$root"
npm ci
npm run tauri build -- --no-bundle

data=${XDG_DATA_HOME:-"$HOME/.local/share"}
dest="$data/linux-soundboard"
apps="$data/applications"
icons="$data/icons/hicolor/scalable/apps"
install -d "$dest" "$apps" "$icons"
install -m 755 src-tauri/target/release/linux-soundboard "$dest/linux-soundboard"
install -m 644 src-tauri/icons/soundboard.svg "$icons/micmash.svg"
taskicon="$data/icons/hicolor/512x512/apps/micmash-rounded.png"
install -Dm644 src-tauri/icons/icon.png "$taskicon"
node --input-type=module - "$apps" "$dest" "$taskicon" <<'JS'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
const [apps, dest, taskicon] = process.argv.slice(2)
const executable = join(dest, 'linux-soundboard').replace(/["\\$`]/g, '\\$&').replace(/%/g, '%%')
const entry = `[Desktop Entry]\nType=Application\nName=MicMash\nExec="${executable}"\nIcon=${taskicon}\nStartupWMClass=linux-soundboard\nTerminal=false\nCategories=AudioVideo;Audio;\n`
writeFileSync(join(apps, 'org.linuxsoundboard.app.desktop'), entry)
writeFileSync(join(apps, 'linux-soundboard.desktop'), entry.replace('[Desktop Entry]', '[Desktop Entry]\nNoDisplay=true'))
JS
printf '%s\n' 'Open MicMash from the application menu. Turn on start at login in Settings.'
