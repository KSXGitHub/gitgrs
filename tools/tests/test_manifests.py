"""What the manifests promise about every crate."""

from __future__ import annotations

import tomllib
import unittest
from pathlib import Path
from typing import Any

from lib import layout


def read(manifest: Path) -> dict[str, Any]:
    return tomllib.loads(manifest.read_text())


class Lints(unittest.TestCase):
    def setUp(self) -> None:
        self.workspace = read(layout.repository_root() / "Cargo.toml")["workspace"]

    def test_unsafe_code_cannot_be_allowed(self) -> None:
        self.assertEqual(self.workspace["lints"]["rust"]["unsafe_code"], "forbid")

    def test_every_member_inherits_them(self) -> None:
        members = [found for pattern in self.workspace["members"] for found in layout.repository_root().glob(pattern)]
        self.assertTrue(members)
        for member in members:
            with self.subTest(member.name):
                self.assertEqual(read(member / "Cargo.toml").get("lints"), {"workspace": True})
