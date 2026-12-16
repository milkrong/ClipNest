"""Download and check each file linked from the built page, without running it."""
import hashlib
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from html.parser import HTMLParser
from pathlib import Path

from build import PACKAGES


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.urls = {}

    def handle_starttag(self, tag, attrs):
        if tag == "a":
            link = dict(attrs)
            if "id" in link or link.get("class") == "checksums":
                self.urls[link.get("id", "checksums")] = link["href"]


def download(url):
    return subprocess.check_output(["curl", "-fsSL", "--retry", "2", "--max-time", "120", url])


def verify(url, checksums):
    name = url.rsplit("/", 1)[1]
    data = download(url)
    magic = b"PK\x03\x04" if name.endswith(".zip") else b"!<arch>\n"
    if not data.startswith(magic) or hashlib.sha256(data).hexdigest() != checksums[name]:
        raise ValueError(f"Bad archive or checksum for {name}")
    print(f"{name}: {len(data)} bytes, SHA-256 OK")


if __name__ == "__main__":
    links = Links()
    out = Path(__file__).parent / "dist"
    links.feed((out / "index.html").read_text(encoding="utf-8"))
    for locale, lang, image in [("en", "en", "preview-en.svg"), ("zh", "zh-CN", "desktop.png")]:
        html = (out / locale / "index.html").read_text(encoding="utf-8")
        if 'href="#model"' not in html or 'id="model"' not in html:
            raise ValueError(f"Missing offline model instructions on /{locale}/")
        for name in ["config.json", "tokenizer.json", "model.safetensors"]:
            if f'/{name}?download=true"' not in html:
                raise ValueError(f"Missing model download for {name} on /{locale}/")
        localized = Links()
        localized.feed(html)
        if localized.urls != links.urls:
            raise ValueError(f"Download links differ on /{locale}/")
        if f'<html lang="{lang}">' not in html or f'src="/{image}"' not in html or not (out / image).is_file():
            raise ValueError(f"Missing language or preview on /{locale}/")
        if f'href="/{locale}/" aria-current="page"' not in html:
            raise ValueError(f"Incorrect language selection on /{locale}/")
    if set(links.urls) != {"mac", "windows", "linux", "checksums"}:
        raise ValueError("Expected all three downloads and SHA256SUMS.txt")
    version = json.loads((out / "version.json").read_text(encoding="utf-8"))["version"]
    if any(f"/download/v{version}/" not in url for url in links.urls.values()):
        raise ValueError("Update feed and download versions differ")
    checksum_url = links.urls.pop("checksums")
    if len(set(links.urls.values())) != 3:
        raise ValueError("Expected three distinct packages")
    for key, suffix in PACKAGES.items():
        if not links.urls[key].endswith("-" + suffix):
            raise ValueError(f"Wrong download for {key}")
    checksums = {}
    for line in download(checksum_url).decode("ascii").splitlines():
        digest, filename = line.split()
        checksums[filename] = digest
    with ThreadPoolExecutor(max_workers=3) as pool:
        downloads = [pool.submit(verify, url, checksums) for url in links.urls.values()]
        for task in downloads:
            task.result()
