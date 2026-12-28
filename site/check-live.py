"""Check the live update feed and every download link after promotion."""
import json
import re
import subprocess
import sys
import time

from verify import Links
from build import PACKAGES, REPO


def read(path):
    return subprocess.check_output([
        "curl", "-fsSL", "--max-time", "12", "https://clipnest.cattenbox.com" + path
    ]).decode("utf-8")


def check(version):
    if json.loads(read("/version.json"))["version"] != version:
        raise ValueError("Update feed has not refreshed")
    base = f"https://github.com/{REPO}/releases/download/v{version}/"
    expected = {key: f"{base}ClipNest-Desktop-{version}-{suffix}" for key, suffix in PACKAGES.items()}
    expected["checksums"] = base + "SHA256SUMS.txt"
    for path in ["/", "/en/", "/zh/"]:
        links = Links()
        links.feed(read(path))
        if links.urls != expected:
            raise ValueError(f"Download links have not refreshed on {path}")
    print(f"Live update feed and all three pages match v{version}")


if __name__ == "__main__":
    version = sys.argv[1]
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit("Expected a stable version")
    for attempt in range(10):
        try:
            check(version)
            break
        except (ValueError, KeyError, subprocess.CalledProcessError) as error:
            if attempt == 9:
                raise
            print(error, flush=True)
            time.sleep(15)
