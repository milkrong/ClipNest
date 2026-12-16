"""Build a static download page from one complete, published GitHub release."""
import json
import re
import shutil
import subprocess
from pathlib import Path
from string import Template

ROOT = Path(__file__).resolve().parent
DESKTOP = ROOT.parent / "desktop"
REPO = "milkrong/ClipNest"
PACKAGES = {"mac": "macOS-arm64.zip", "windows": "Windows-x64.zip", "linux": "Linux-arm64.deb"}


def release_fields(release):
    tag = release["tag_name"]
    if release["draft"] or release["prerelease"] or not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError(f"Expected a published stable version, got {tag!r}")
    assets = {item["name"]: item for item in release["assets"]}
    base = f"https://github.com/{REPO}/releases/download/{tag}/"
    fields = {"tag": tag, "version": tag[1:]}
    files = {key: f"ClipNest-Desktop-{tag[1:]}-{suffix}" for key, suffix in PACKAGES.items()}
    files["checksums"] = "SHA256SUMS.txt"
    for key, name in files.items():
        asset = assets.get(name)
        if (not asset or asset["state"] != "uploaded" or asset["size"] <= 0
                or asset["browser_download_url"] != base + name):
            raise ValueError(f"Missing or invalid release asset: {name}")
        fields[key] = asset["browser_download_url"]
        fields[key + "_size"] = f'{asset["size"] / 1_000_000:.1f} MB'
    return fields


if __name__ == "__main__":
    release = json.loads(subprocess.check_output([
        "curl", "-fsSL", "--retry", "2", "--max-time", "30",
        f"https://api.github.com/repos/{REPO}/releases/latest",
    ]))
    fields = release_fields(release)
    page = Template((ROOT / "index.html").read_text(encoding="utf-8")).substitute(fields)
    out = ROOT / "dist"
    out.mkdir(exist_ok=True)
    for file in ["site.css", "platform.mjs", "_headers"]:
        shutil.copyfile(ROOT / file, out / file)
    shutil.copyfile(DESKTOP / "Desktop.png", out / "desktop.png")
    shutil.copyfile(DESKTOP / "src-tauri/icons/128x128@2x.png", out / "icon.png")
    (out / "index.html").write_text(page, encoding="utf-8")
    print(f"Built ClipNest {fields['tag']} in {out}")
