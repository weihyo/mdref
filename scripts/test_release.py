"""Exercise the release boundary with temporary archives and no network."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from plan_release import TARGETS, plan
from release_archive import package, verify
from stage_release import stage


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_plan_requires_the_exact_cargo_tag(self):
        for tag in ["1.2.3", "v1.2.4"]:
            with self.assertRaises(ValueError):
                plan("1.2.3", tag)
        matrix = plan("1.2.3-rc.1", "v1.2.3-rc.1")
        self.assertEqual(len(matrix), 4)
        self.assertEqual({row["target"] for row in matrix}, set(TARGETS))

    def test_archives_are_repeatable_and_match_the_build(self):
        for target in TARGETS:
            with self.subTest(target=target):
                binary = self.root / ("mdref.exe" if "windows" in target else "mdref")
                binary.write_bytes(b"built binary")
                archive = package(target, binary, self.root)
                verify(archive, binary)
                original = archive.read_bytes()
                package(target, binary, self.root)
                self.assertEqual(archive.read_bytes(), original)
                binary.write_bytes(b"changed")
                with self.assertRaises(ValueError):
                    verify(archive, binary)

    def test_only_complete_verified_bundles_can_be_staged(self):
        files = []
        for target in TARGETS:
            directory = self.root / target
            directory.mkdir()
            extension = "zip" if "windows" in target else "tar.xz"
            path = directory / f"mdref-{target}.{extension}"
            path.write_bytes(target.encode())
            files.append({"path": f"{target}/{path.name}", "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})

        def write_manifest():
            data = json.dumps({"version": "v1", "revision": "abc", "artifacts": files}).encode()
            (self.root / "manifest.json").write_bytes(data)
            return hashlib.sha256(data).hexdigest()

        output = self.root / "dist"
        digest = write_manifest()
        for tag, revision, checksum in [("v2", "abc", digest), ("v1", "def", digest), ("v1", "abc", "wrong")]:
            with self.assertRaises(ValueError):
                stage(self.root, output, tag, revision, checksum)
        last = files.pop()
        with self.assertRaises(ValueError):
            stage(self.root, output, "v1", "abc", write_manifest())
        files.append(last)
        digest = write_manifest()
        path.write_bytes(b"changed in transit")
        with self.assertRaises(ValueError):
            stage(self.root, output, "v1", "abc", digest)
        path.unlink()
        with self.assertRaises(FileNotFoundError):
            stage(self.root, output, "v1", "abc", digest)
        self.assertFalse(output.exists())

        path.write_bytes(target.encode())
        stage(self.root, output, "v1", "abc", digest)
        self.assertEqual(len(list(output.iterdir())), 5)
        sums = (output / "SHA256SUMS.txt").read_text().splitlines()
        self.assertEqual([line.split()[1] for line in sums], [
            "mdref-aarch64-apple-darwin.tar.xz",
            "mdref-aarch64-unknown-linux-gnu.tar.xz",
            "mdref-x86_64-unknown-linux-gnu.tar.xz",
            "mdref-x86_64-pc-windows-msvc.zip",
        ])
        for item in files:
            asset = output / Path(item["path"]).name
            self.assertEqual(asset.read_bytes(), (self.root / item["path"]).read_bytes())
            self.assertIn(f"{item['sha256']}  {asset.name}\n", (output / "SHA256SUMS.txt").read_text())
