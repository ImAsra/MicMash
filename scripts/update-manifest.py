"""Combine the signed Linux and Windows artifacts from one release tag."""
import json
import os
import re
from pathlib import Path
from urllib.parse import quote

def manifest(root, tag, repository):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError("Expected a stable version tag")
    platforms = {}
    for folder, pattern, target in [
        ("x86_64", "*.AppImage", "linux-x86_64"),
        ("aarch64", "*.AppImage", "linux-aarch64"),
        ("windows", "MicMash-Setup-x64.exe", "windows-x86_64")
    ]:
        asset, = (root / folder).glob(pattern)
        signature = Path(str(asset) + ".sig").read_text().strip()
        if not signature or not asset.stat().st_size:
            raise ValueError(f"Missing payload or signature for {target}")
        platforms[target] = {
            "url": f"https://github.com/{repository}/releases/download/{tag}/{quote(asset.name)}",
            "signature": signature,
        }
    notes = (root / "changelog/release-notes.md").read_text().strip()
    if not notes:
        raise ValueError("Missing release notes")
    return {"version": tag[1:], "notes": notes, "platforms": platforms}

if __name__ == "__main__":
    data = manifest(Path("bundles"), os.environ["GITHUB_REF_NAME"], os.environ["GITHUB_REPOSITORY"])
    Path("latest.json").write_text(json.dumps(data, indent=2))
