"""Build and validate the files for one ClipNest Desktop release."""
import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

DESKTOP = Path(__file__).resolve().parents[1]
TAURI = DESKTOP / "src-tauri"


def version(tag=""):
    # The release gate runs on Ubuntu with Python 3.11 or newer.
    import tomllib

    package = json.loads((DESKTOP / "package.json").read_bytes())["version"]
    config = json.loads((TAURI / "tauri.conf.json").read_bytes())["version"]
    cargo = tomllib.loads((TAURI / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    locked = tomllib.loads((TAURI / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    lock = next(p["version"] for p in locked if p["name"] == cargo["name"])
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", package):
        raise SystemExit("Expected a stable MAJOR.MINOR.PATCH version.")
    if len({package, config, cargo["version"], lock}) != 1:
        raise SystemExit("package.json, tauri.conf.json, Cargo.toml and Cargo.lock must agree.")
    if tag and tag != "v" + package:
        raise SystemExit(f"Expected tag v{package}.")
    return package


def windows(target, output):
    name = f"ClipNest-Desktop-{version()}-Windows-x64"
    loader = target / "WebView2Loader.dll"
    if not loader.is_file():
        # MSVC links statically. Resolve the DLL from the locked crate instead
        # of relying on Cargo's internal build directory layout.
        metadata = json.loads(subprocess.check_output([
            "cargo", "metadata", "--format-version", "1", "--locked",
            "--filter-platform", "x86_64-pc-windows-msvc",
        ], cwd=TAURI))
        crates = [Path(p["manifest_path"]).parent for p in metadata["packages"]
                  if p["name"] == "webview2-com-sys"]
        if len(crates) != 1:
            raise SystemExit("Expected one locked webview2-com-sys dependency.")
        loader = crates[0] / "x64" / "WebView2Loader.dll"
    files = [target / "clipnest.exe", target / "clipnest-mcp.exe", loader]
    for file in files:
        data = file.read_bytes()
        pe = int.from_bytes(data[60:64], "little")
        if data[:2] != b"MZ" or data[pe:pe+6] != b"PE\0\0\x64\x86":
            raise SystemExit(f"Expected an x64 Windows binary: {file}")
    output.mkdir(parents=True, exist_ok=True)
    with ZipFile(output / (name + ".zip"), "w", ZIP_DEFLATED) as archive:
        for file in files + [DESKTOP / "README.md", DESKTOP / "Memory.md"]:
            archive.write(file, name + "/" + file.name)


def checksums(output):
    prefix = f"ClipNest-Desktop-{version()}-"
    lines = []
    for suffix in ["Linux-arm64.deb", "Windows-x64.zip", "macOS-arm64.zip"]:
        path = output / (prefix + suffix)
        if not path.is_file() or not path.stat().st_size:
            raise SystemExit(f"Missing or empty package: {path.name}")
        if path.suffix == ".zip":
            with ZipFile(path) as z:
                names = {Path(n).name for n in z.namelist()}
                required = ({"clipnest.exe", "clipnest-mcp.exe", "WebView2Loader.dll"}
                            if "Windows" in suffix else {"clipnest", "clipnest-mcp", "Info.plist"})
                if not required <= names or z.testzip():
                    raise SystemExit(f"Incomplete or corrupt ZIP: {path.name}")
        elif path.read_bytes()[:8] != b"!<arch>\n":
            raise SystemExit("Invalid Debian archive.")
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    (output / "SHA256SUMS.txt").write_text("".join(lines), encoding="ascii")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("version").add_argument("tag", nargs="?", default="")
    win = commands.add_parser("windows")
    win.add_argument("target", type=Path)
    win.add_argument("output", type=Path)
    commands.add_parser("checksums").add_argument("output", type=Path)
    args = parser.parse_args()
    if args.command == "version":
        print(version(args.tag))
    elif args.command == "windows":
        windows(args.target, args.output)
    else:
        checksums(args.output)
