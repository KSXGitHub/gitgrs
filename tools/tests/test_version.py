"""The shape of a version, and the files it is read from."""

from __future__ import annotations

import unittest

from lib import layout, version
from lib.version import VersionError

LOCKFILE = """
version = 4

[[package]]
name = "gitgrs"
version = "1.2.3-rc.1"

[[package]]
name = "gix"
version = "0.91.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"""


class IsVersion(unittest.TestCase):
    def test_accepts_every_documented_shape(self) -> None:
        for candidate in ("0.0.0", "0.1.2", "1.0.0", "1.2.3-rc.1", "0.0.0-rc.0", "1.0.0-alpha", "10.20.30-x-y.7"):
            with self.subTest(candidate):
                self.assertTrue(version.is_version(candidate))

    def test_rejects_anything_else(self) -> None:
        for candidate in (
            "",
            "v1.2.3",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-",
            "1.2.3-rc..1",
            "1.2.3-01",
            "1.2.3+build",
            "1.2.3 ",
            "1.2.3\n",
            "release 1.2.3",
        ):
            with self.subTest(candidate):
                self.assertFalse(version.is_version(candidate))


class IsPrerelease(unittest.TestCase):
    def test_a_suffix_marks_a_prerelease(self) -> None:
        self.assertTrue(version.is_prerelease("1.2.3-rc.1"))
        self.assertFalse(version.is_prerelease("1.2.3"))


class StripRefPrefix(unittest.TestCase):
    def test_drops_the_prefix_of_a_tag_alone(self) -> None:
        self.assertEqual(version.strip_ref_prefix("refs/tags/1.2.3"), "1.2.3")
        self.assertEqual(version.strip_ref_prefix("1.2.3"), "1.2.3")
        self.assertEqual(version.strip_ref_prefix("refs/heads/1.2.3"), "refs/heads/1.2.3")


class ManifestVersion(unittest.TestCase):
    def test_reads_the_workspace_version(self) -> None:
        self.assertEqual(version.manifest_version('[workspace.package]\nversion = "1.2.3"\n'), "1.2.3")

    def test_refuses_a_manifest_without_one(self) -> None:
        for text in ("", '[package]\nversion = "1.2.3"\n', "[workspace.package]\nversion = 1\n"):
            with self.subTest(text), self.assertRaises(VersionError):
                version.manifest_version(text)

    def test_refuses_a_manifest_that_does_not_parse(self) -> None:
        with self.assertRaises(VersionError):
            version.manifest_version("[workspace")


class WithVersion(unittest.TestCase):
    def test_replaces_the_workspace_version_alone(self) -> None:
        before = '[other]\nversion = "1.2.3"\n[workspace.package]\nrust-version = "1.9"\nversion = "1.2.3"\n'
        after = '[other]\nversion = "1.2.3"\n[workspace.package]\nrust-version = "1.9"\nversion = "1.2.4-rc.1"\n'
        self.assertEqual(version.with_version(before, "1.2.4-rc.1"), after)

    def test_refuses_what_is_not_a_version(self) -> None:
        with self.assertRaises(VersionError):
            version.with_version('[workspace.package]\nversion = "1.2.3"\n', "v1.2.4")

    def test_refuses_a_spelling_it_cannot_replace(self) -> None:
        with self.assertRaises(VersionError):
            version.with_version("[workspace.package]\nversion = '1.2.3'\n", "1.2.4")


class LockfileVersions(unittest.TestCase):
    def test_reads_the_members_and_leaves_the_dependencies_out(self) -> None:
        self.assertEqual(version.lockfile_versions(LOCKFILE), {"gitgrs": "1.2.3-rc.1"})

    def test_refuses_a_lockfile_without_a_member(self) -> None:
        with self.assertRaises(VersionError):
            version.lockfile_versions("version = 4\n")


class ThisCheckout(unittest.TestCase):
    def test_every_member_is_locked_at_the_manifest_version(self) -> None:
        root = layout.repository_root()
        stated = version.read_manifest_version(root)
        self.assertTrue(version.is_version(stated))
        locked = version.lockfile_versions((root / version.LOCKFILE).read_text(encoding="utf-8"))
        self.assertEqual(set(locked.values()), {stated})
