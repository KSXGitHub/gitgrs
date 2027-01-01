"""What is in an AppImage."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

from lib import appimage, layout
from lib.run import CommandError

ASSETS = layout.repository_root() / "assets"


class AppImage(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.binary = self.root / "gitgrs"
        self.binary.write_text('#!/bin/sh\n[ "$1" = --version ] && echo gitgrs 1.2.3\n', encoding="utf-8")

    def test_everything_is_where_it_is_looked_for(self) -> None:
        app = self.root / "app"
        appimage.lay_out(app, self.binary, ASSETS)
        # It works wherever it is mounted.
        moved = app.rename(self.root / "moved")
        self.assertEqual({path.name for path in moved.iterdir()}, {"AppRun", "gitgrs.desktop", "gitgrs.svg", "usr"})
        for name, place in {
            "gitgrs.desktop": "usr/share/applications/gitgrs.desktop",
            "gitgrs.svg": "usr/share/icons/hicolor/scalable/apps/gitgrs.svg",
        }.items():
            with self.subTest(name):
                self.assertEqual((moved / name).read_bytes(), (ASSETS / name).read_bytes())
                self.assertTrue((moved / place).is_file() and not (moved / place).is_symlink())
        licences = "usr/share/doc/gitgrs/appimage-runtime.txt"
        self.assertEqual((moved / licences).read_bytes(), (ASSETS / "appimage-runtime.txt").read_bytes())
        self.assertEqual(subprocess.check_output([moved / "AppRun", "--version"]), b"gitgrs 1.2.3\n")

    def test_the_licences_are_those_of_the_pinned_runtime(self) -> None:
        release = appimage.RUNTIME.url.split("/")[-2]
        text = (ASSETS / appimage.RUNTIME_LICENCES).read_text(encoding="utf-8")
        for address in ("releases/tag", "tree"):
            self.assertIn(f"https://github.com/AppImage/type2-runtime/{address}/{release}\n", text)

    def test_another_program_is_refused(self) -> None:
        self.binary.chmod(0o755)
        appimage.check(self.binary, "gitgrs 1.2.3")
        with self.assertRaisesRegex(CommandError, "1.2.3"):
            appimage.check(self.binary, "gitgrs 1.2.4")
