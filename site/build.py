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
    fields["model_base"] = "https://huggingface.co/BAAI/bge-small-zh-v1.5/resolve/7999e1d3359715c523056ef9478215996d62a620"
    fields["model_dir"] = "bge-small-zh-v1.5-7999e1d"
    template = Template((ROOT / "index.html").read_text(encoding="utf-8"))
    out = ROOT / "dist"
    out.mkdir(exist_ok=True)
    (out / "version.json").write_text(json.dumps({"version": fields["version"]}) + "\n", encoding="utf-8")
    for file in ["site.css", "platform.mjs", "language.js", "preview-en.svg", "_headers"]:
        shutil.copyfile(ROOT / file, out / file)
    shutil.copyfile(DESKTOP / "Desktop.png", out / "desktop.png")
    shutil.copyfile(DESKTOP / "icons/128x128@2x.png", out / "icon.png")
    placeholders = {key: value if key.startswith("model_") else "$" + key
                    for key, value in fields.items()}
    for locale, lang in [("en", "en"), ("zh", "zh-CN")]:
        messages = json.loads((ROOT / f"{locale}.json").read_text(encoding="utf-8"))
        copy = {key: Template(value).substitute(placeholders) for key, value in messages.items()}
        page = template.substitute(
            placeholders, **copy, locale=locale, lang=lang,
            zh_current=' aria-current="page"' if locale == "zh" else "",
            en_current=' aria-current="page"' if locale == "en" else "",
        )
        (out / f"{locale}.template.txt").write_text(page, encoding="utf-8")
        page = Template(page).substitute(fields)
        (out / locale).mkdir(exist_ok=True)
        (out / locale / "index.html").write_text(page, encoding="utf-8")
    shutil.copyfile(out / "en/index.html", out / "index.html")
    print(f"Built ClipNest {fields['tag']} in {out}")
