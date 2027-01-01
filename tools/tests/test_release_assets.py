"""The files of a release, and whether it is published as a pre-release."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

from lib.version import VersionError

from lib import release_assets

ASSET = Path("dist/gitgrs-x86_64-unknown-linux-musl")


class Collect(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.binary = self.root / "gitgrs"
        self.binary.write_bytes(b"#!/bin/sh\nexit 7\n")

    def test_the_binary_is_named_after_its_target_and_runs(self) -> None:
        asset = release_assets.collect(self.binary, "some-target", self.root / "dist")
        self.assertEqual(asset.name, "gitgrs-some-target")
        self.assertEqual(subprocess.run([asset]).returncode, 7)

    def test_sha256sum_accepts_the_checksum(self) -> None:
        dist = release_assets.collect(self.binary, "some-target", self.root / "dist").parent
        checked = subprocess.run(["sha256sum", "--check", "--strict", release_assets.CHECKSUMS], cwd=dist)
        self.assertEqual(checked.returncode, 0)

    def test_nothing_of_an_earlier_run_is_left(self) -> None:
        dist = self.root / "dist"
        dist.mkdir()
        (dist / "stale").touch()
        release_assets.collect(self.binary, "some-target", dist)
        self.assertEqual({path.name for path in dist.iterdir()}, {"gitgrs-some-target", "SHA256SUMS"})


class PublishCommand(unittest.TestCase):
    def test_a_version_without_a_suffix_is_an_official_release(self) -> None:
        command = release_assets.publish_command("refs/tags/1.2.3", [ASSET])
        self.assertEqual(command[:4], ["gh", "release", "create", "1.2.3"])
        self.assertNotIn("--prerelease", command)
        self.assertEqual(command[-1], ASSET)

    def test_a_version_with_a_suffix_is_a_prerelease(self) -> None:
        self.assertIn("--prerelease", release_assets.publish_command("1.2.3-rc.1", [ASSET]))

    def test_a_tag_that_does_not_exist_is_never_created(self) -> None:
        self.assertIn("--verify-tag", release_assets.publish_command("1.2.3", [ASSET]))

    def test_refuses_what_is_no_version(self) -> None:
        with self.assertRaises(VersionError):
            release_assets.publish_command("refs/heads/master", [ASSET])

    def test_refuses_to_upload_nothing(self) -> None:
        with self.assertRaises(VersionError):
            release_assets.publish_command("1.2.3", [])
