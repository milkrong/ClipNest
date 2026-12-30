"""Build and validate the files for one ClipNest Desktop release."""
import argparse
import hashlib
import json
import re
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

DESKTOP = Path(__file__).resolve().parents[1]


def version(tag=""):
    # The release gate runs on Ubuntu with Python 3.11 or newer.
    import tomllib

    cargo = tomllib.loads((DESKTOP / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    locked = tomllib.loads((DESKTOP / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    package = cargo["version"]
    lock = next(p["version"] for p in locked if p["name"] == cargo["name"])
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}(?:-alpha\.[1-9][0-9]*)?", package):
        raise SystemExit("Expected MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-alpha.N.")
    if package != lock:
        raise SystemExit("Cargo.toml and Cargo.lock must agree.")
    if tag and "-" in package:
        raise SystemExit("Prerelease source cannot publish a stable tag.")
    if tag and tag != "v" + package:
        raise SystemExit(f"Expected tag v{package}.")
    return package


def debian_version():
    # Debian sorts '~' before the eventual stable release.
    return version().replace("-alpha.", "~alpha.")


def windows(target, output):
    name = f"ClipNest-Desktop-{version()}-Windows-x64"
    files = [target / "clipnest.exe", target / "clipnest-mcp.exe"]
    for file in files:
        data = file.read_bytes()
        pe = int.from_bytes(data[60:64], "little")
        if data[:2] != b"MZ" or data[pe:pe+6] != b"PE\0\0\x64\x86":
            raise SystemExit(f"Expected an x64 Windows binary: {file}")
        if b"vcruntime140" in data.lower():
            raise SystemExit(f"{file} needs the Visual C++ runtime. Link it statically.")
    output.mkdir(parents=True, exist_ok=True)
    with ZipFile(output / (name + ".zip"), "w", ZIP_DEFLATED) as archive:
        for file in files + [DESKTOP / "README.md", DESKTOP / "Memory.md"]:
            archive.write(file, name + "/" + file.name)


def promote(output, run, sha):
    """Verify the exact preview files before giving them stable names."""
    prefix = f"ClipNest-Desktop-{version()}-"
    preview = f"{prefix}dev.{run}.{sha}-"
    sums = (output / "SHA256SUMS.txt").read_text(encoding="ascii").splitlines()
    expected = {}
    renames = {}
    for suffix in SUFFIXES:
        source = output / (preview + suffix)
        expected[source.name] = hashlib.sha256(source.read_bytes()).hexdigest()
        renames[source] = output / (prefix + suffix)
    if set(output.iterdir()) != set(renames) | {output / "SHA256SUMS.txt"}:
        raise SystemExit("Unexpected prerelease assets.")
    if sorted(sums) != sorted(f"{digest}  {name}" for name, digest in expected.items()):
        raise SystemExit("Prerelease checksum mismatch.")
    for source, target in renames.items():
        source.rename(target)
    checksums(output)


SUFFIXES = ("Linux-arm64.deb", "Windows-x64.zip", "macOS-arm64.zip")


def checksums(output):
    prefix = f"ClipNest-Desktop-{version()}-"
    lines = []
    for suffix in SUFFIXES:
        path = output / (prefix + suffix)
        if not path.is_file() or not path.stat().st_size:
            raise SystemExit(f"Missing or empty package: {path.name}")
        if path.suffix == ".zip":
            with ZipFile(path) as z:
                names = {Path(n).name for n in z.namelist()}
                required = ({"clipnest.exe", "clipnest-mcp.exe"}
                            if "Windows" in suffix else {"clipnest", "clipnest-mcp", "Info.plist"})
                if not required <= names or z.testzip():
                    raise SystemExit(f"Incomplete or corrupt ZIP: {path.name}")
        elif path.read_bytes()[:8] != b"!<arch>\n":
            raise SystemExit("Invalid Debian archive.")
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    (output / "SHA256SUMS.txt").write_text("".join(lines), encoding="ascii")
    manifest = {"version": version(), "sizes": {
        prefix + suffix: (output / (prefix + suffix)).stat().st_size for suffix in SUFFIXES
    }}
    (output / "clipnest-site.json").write_text(json.dumps(manifest) + "\n", encoding="ascii")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("version").add_argument("tag", nargs="?", default="")
    win = commands.add_parser("windows")
    win.add_argument("target", type=Path)
    win.add_argument("output", type=Path)
    commands.add_parser("checksums").add_argument("output", type=Path)
    preview = commands.add_parser("promote")
    preview.add_argument("output", type=Path)
    preview.add_argument("run", type=int)
    preview.add_argument("sha")
    args = parser.parse_args()
    if args.command == "version":
        print(version(args.tag))
    elif args.command == "windows":
        windows(args.target, args.output)
    elif args.command == "promote":
        promote(args.output, args.run, args.sha)
    else:
        checksums(args.output)
