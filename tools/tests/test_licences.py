"""Which crates are in a binary, and which of their licences are shown."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import Any

from lib import licences
from lib.licences import Crate, LicenceError


def package(name: str, *, kind: str = "lib", source: str | None = "registry") -> dict[str, Any]:
    return {
        "id": name,
        "name": name,
        "version": "1.0.0",
        "source": source,
        "license": "MIT",
        "authors": [],
        "repository": None,
        "manifest_path": f"/{name}/Cargo.toml",
        "targets": [{"kind": [kind]}],
    }


def depends(name: str, kind: str | None = None) -> dict[str, Any]:
    return {"pkg": name, "dep_kinds": [{"kind": kind}]}


class LinkedCrates(unittest.TestCase):
    def test_what_only_runs_during_the_build_is_left_out(self) -> None:
        packages = [
            package("program", kind="bin", source=None),
            package("member", source=None),
            package("library"),
            package("macro", kind="proc-macro"),
            package("of-macro"),
            package("of-build"),
            package("of-test"),
            package("unrelated"),
        ]
        edges = {
            "program": [depends("member"), depends("of-test", "dev")],
            "member": [depends("library"), depends("macro"), depends("of-build", "build")],
            "macro": [depends("of-macro")],
        }
        nodes = [{"id": one["id"], "deps": edges.get(one["id"], [])} for one in packages]
        metadata = {"packages": packages, "resolve": {"nodes": nodes}}
        found = licences.linked_crates(metadata, "program")
        self.assertEqual([crate.title() for crate in found], ["library 1.0.0"])
        self.assertEqual(found[0].home, "https://crates.io/crates/library")
        with self.assertRaises(LicenceError):
            licences.linked_crates(metadata, "library")


class ChosenLicences(unittest.TestCase):
    def test_the_choice_that_asks_for_the_least_is_taken(self) -> None:
        for expression, expected in {
            "MIT": {"MIT"},
            "Apache-2.0/MIT": {"MIT"},
            "Apache-2.0 OR GPL-2.0-only": {"Apache-2.0"},
            "(MIT OR Apache-2.0) AND Unicode-3.0": {"MIT", "Unicode-3.0"},
            "Apache-2.0 WITH LLVM-exception OR Apache-2.0": {"Apache-2.0"},
            "MPL-2.0 WITH a AND ISC": {"MPL-2.0 WITH a", "ISC"},
            "MIT AND BSL-1.0 OR Apache-2.0": {"Apache-2.0"},
        }.items():
            with self.subTest(expression):
                self.assertEqual(licences.chosen_licences(expression), expected)

    def test_nonsense_is_refused(self) -> None:
        for expression in ("", "(MIT", "MIT)", "MIT OR", "MIT Apache-2.0", "AND"):
            with self.subTest(expression), self.assertRaises(LicenceError):
                licences.chosen_licences(expression)


class Notice(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def crate(self, name: str, licence: str, files: dict[str, str], *, authors: tuple[str, ...] = ()) -> Crate:
        directory = self.root / name
        directory.mkdir()
        for file, text in files.items():
            (directory / file).parent.mkdir(exist_ok=True)
            (directory / file).write_text(text, encoding="utf-8")
        return Crate(name, "1.0.0", licence, authors, f"https://example.com/{name}", directory)

    def test_the_licences_that_are_not_chosen_are_left_out(self) -> None:
        files = {
            "LICENSE-MIT": "the chosen one\r\n\r\n\r\n\r\nends \n",
            "LICENSE-APACHE.md": "another",
            "UNLICENSE": "a third",
            "LICENSE-BoringSSL": "a part",
            "LICENSE-THIRD-PARTY/one": "somebody else",
            "README.md": "about it",
        }
        crate = self.crate("several", "MIT OR Apache-2.0 OR Unlicense", files)
        expected = ["a part", "the chosen one\n\nends", "somebody else"]
        self.assertEqual(licences.legal_texts(crate), expected)

    def test_a_text_is_there_once_for_all_its_crates(self) -> None:
        crates = [self.crate(name, "MIT", {"LICENSE": "shared"}) for name in ("one", "two")]
        text = licences.notice(crates)
        self.assertEqual(text.count("shared"), 1)
        self.assertIn("one 1.0.0, https://example.com/one\ntwo 1.0.0, https://example.com/two\n====", text)
        for name in licences.NO_CRATES:
            self.assertIn(name, text)

    def test_a_package_without_a_text_gets_the_usual_one(self) -> None:
        apache = "Apache License\nEND OF TERMS"
        crates = [
            self.crate("other", "Apache-2.0", {"LICENSE": apache}),
            self.crate("bare", "Apache-2.0", {}),
            self.crate("named", "MIT OR Apache-2.0", {}, authors=("Ada", "Ben")),
            self.crate("fonts", "MIT AND OFL-1.1", {}),
        ]
        text = licences.notice(crates)
        self.assertIn("other 1.0.0, https://example.com/other\nbare 1.0.0", text)
        self.assertIn(f"Copyright (c) Ada, Ben\n\n{licences.MIT}", text)
        self.assertIn("Copyright (c) the authors of fonts", text)
        with self.assertRaises(LicenceError):
            licences.notice([self.crate("odd", "MPL-2.0", {})])
