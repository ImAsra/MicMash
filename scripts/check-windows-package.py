"""Verify the offline payload without running any installer."""
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import subprocess
import zipfile

root = Path(__file__).resolve().parents[1]
target = root / "target-windows"
bin_dir = target / "x86_64-pc-windows-gnu/release"
cache = target / "offline"

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").digest()

with TemporaryDirectory() as output:
    subprocess.run(["7z", "x", "-y", "-o" + output, str(target / "MicMash-Setup-x64.exe")], check=True, stdout=subprocess.DEVNULL)
    folder = Path(output)
    for name, original in [("preflight.exe", cache / "preflight.exe"), ("MicMash.exe", bin_dir / "linux-soundboard.exe"),
                           ("WebView2Loader.dll", bin_dir / "WebView2Loader.dll"),
                           ("WebView2.exe", cache / "webview.exe")]:
        found, = folder.rglob(name)
        assert sha(found) == sha(original), name
        if name != "WebView2.exe":
            with found.open("rb") as f:
                f.seek(60)
                f.seek(int.from_bytes(f.read(4),"little"))
                assert f.read(6) == b"PE\x00\x00\x64\x86", name
    with zipfile.ZipFile(cache / "cable.zip") as cable:
        for name in cable.namelist():
            assert (folder / "VB-CABLE" / name).read_bytes() == cable.read(name), name
        assert 'VBCABLE_Setup_x64.exe' in cable.namelist()
        print(f"Verified x64 application, loader, offline runtime and all {len(cable.namelist())} original VB-CABLE files.")
