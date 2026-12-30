"""Exercise promotion with small archives and no network or credentials."""
import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

import release


class PromotionTests(unittest.TestCase):
    def test_prerelease_source_cannot_publish_stable_or_prerelease_v_tag(self):
        if "-" not in release.version():
            self.skipTest("stable source")
        for tag in ["v1.1.1", "v" + release.version()]:
            with self.assertRaisesRegex(SystemExit, "cannot publish a stable tag"):
                release.version(tag)
        self.assertEqual(release.debian_version(), release.version().replace("-alpha.", "~alpha."))

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.prefix = f"ClipNest-Desktop-{release.version()}-"
        self.files = {}
        for suffix in release.SUFFIXES:
            name = self.prefix + "dev.23.abcdef12-" + suffix
            path = self.root / name
            if suffix.endswith(".deb"):
                path.write_bytes(b"!<arch>\n")
            else:
                with ZipFile(path, "w") as archive:
                    names = (["clipnest", "clipnest-mcp", "Info.plist"] if suffix.startswith("mac")
                             else ["clipnest.exe", "clipnest-mcp.exe"])
                    for file in names:
                        archive.writestr(file, b"test")
            self.files[suffix] = path
        (self.root / "SHA256SUMS.txt").write_text("".join(
            f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
            for path in self.files.values()
        ))

    def test_stable_binaries_are_identical_and_match_site_manifest(self):
        originals = {self.prefix + key: path.read_bytes() for key, path in self.files.items()}
        release.promote(self.root, 23, "abcdef12")
        for name, data in originals.items():
            self.assertEqual((self.root / name).read_bytes(), data)
        self.assertEqual(json.loads((self.root / "clipnest-site.json").read_text()), {
            "version": release.version(), "sizes": {name: len(data) for name, data in originals.items()}
        })
        self.assertNotIn("dev.", (self.root / "SHA256SUMS.txt").read_text())

    def test_modified_package_is_rejected(self):
        self.files["Linux-arm64.deb"].write_bytes(b"!<arch>\nchanged")
        with self.assertRaisesRegex(SystemExit, "checksum mismatch"):
            release.promote(self.root, 23, "abcdef12")

    def test_extra_package_is_rejected(self):
        (self.root / "ClipNest-Desktop-extra.zip").touch()
        with self.assertRaisesRegex(SystemExit, "Unexpected"):
            release.promote(self.root, 23, "abcdef12")


if __name__ == "__main__":
    unittest.main()
