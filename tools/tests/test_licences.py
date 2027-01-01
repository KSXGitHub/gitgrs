"""What is in a binary, and which licences are shown for it."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import Any

from lib import licences
from lib.document import Document, Paragraph, Preformatted, Span
from lib.licences import Crate, LicenceError
from lib.notices import Group, Part


def plain(text: str) -> Document:
    return (Preformatted(text),)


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


class Texts(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def crate(self, name: str, licence: str, files: dict[str, str], *, authors: tuple[str, ...] = ()) -> Crate:
        directory = self.root / name
        directory.mkdir()
        for file, text in files.items():
            (directory / file).parent.mkdir(exist_ok=True, parents=True)
            (directory / file).write_text(text, encoding="utf-8")
        return Crate(name, "1.0.0", licence, authors, f"https://example.com/{name}", directory)

    def test_the_licences_that_are_not_chosen_are_left_out(self) -> None:
        files = {
            "LICENSE-MIT": "the chosen one",
            "LICENSE-APACHE.md": "another",
            "UNLICENSE": "a third",
            "LICENSE-BoringSSL": "a part",
            "LICENSE-THIRD-PARTY/one.md": "`somebody` else",
            "README.md": "about it",
            "c_src/part/LICENSE-APACHE": "of a part",
            "tests/fonts/LICENSE": "of a font",
        }
        crate = self.crate("several", "MIT OR Apache-2.0 OR Unlicense", files)
        markdown = (Paragraph((Span("somebody", is_code=True), Span(" else"))),)
        expected = [plain("a part"), plain("the chosen one"), markdown, plain("of a part")]
        self.assertEqual(licences.legal_texts(crate), expected)

    def test_a_text_that_cannot_be_shown_is_an_error_that_names_the_crate(self) -> None:
        with self.assertRaisesRegex(LicenceError, "odd: LICENSE.html"):
            licences.legal_texts(self.crate("odd", "MIT", {"LICENSE.html": "<p>text</p>"}))

    def test_every_crate_is_there_and_what_is_no_crate_as_well(self) -> None:
        crates = [self.crate(name, "MIT AND ISC", {"LICENSE": name, "COPYING": name}) for name in ("one", "two")]
        *others, one, two = licences.crates_group(crates).parts
        self.assertEqual([part.name for part in others], list(licences.NO_CRATES))
        self.assertEqual(one, Part("one 1.0.0", (plain("one"),), "ISC and MIT", "https://example.com/one"))
        self.assertEqual(two.texts, (plain("two"),))

    def test_a_package_without_a_text_gets_the_usual_one(self) -> None:
        apache = "  Apache License\nEND OF TERMS"
        crates = [
            self.crate("other", "Apache-2.0", {"LICENSE": apache}),
            *(self.crate(f"short-{number}", "Apache-2.0", {"LICENSE": "Apache License"}) for number in range(2)),
            self.crate("bare", "Apache-2.0", {}),
            self.crate("named", "MIT OR Apache-2.0", {}, authors=("Ada", "Ben")),
            self.crate("fonts", "MIT AND OFL-1.1", {}),
        ]
        parts = {part.name: part.texts for part in licences.crates_group(crates).parts}
        remark, text = parts["bare 1.0.0"]
        self.assertIn("no text of its licence", str(remark))
        self.assertEqual(text, plain(apache))
        self.assertEqual(parts["named 1.0.0"], (remark, licences.mit("Ada, Ben")))
        self.assertEqual(parts["fonts 1.0.0"], (remark, licences.mit("the authors of fonts")))
        self.assertEqual(licences.mit("Ada")[0], Paragraph((Span("Copyright (c) Ada"),)))
        with self.assertRaises(LicenceError):
            licences.crates_group([self.crate("odd", "MPL-2.0", {})])

    def test_every_font_has_the_text_beside_it(self) -> None:
        files = {f"fonts/{file}": f"about {name}" for name, file in licences.FONTS.items()}
        crate = self.crate(licences.FONT_PACKAGE, "MIT", files)
        parts = licences.fonts_group([crate]).parts
        self.assertEqual([part.name for part in parts], list(licences.FONTS))
        self.assertEqual(parts[0].texts, (plain(f"about {parts[0].name}"),))
        (crate.directory / "fonts" / "new.txt").write_text("about a new one", encoding="utf-8")
        for crates in ([crate], []):
            with self.subTest(crates), self.assertRaises(LicenceError):
                licences.fonts_group(crates)


class Highlighting(unittest.TestCase):
    def test_a_syntax_is_named_after_its_directory(self) -> None:
        listing = {
            "syntaxes/02_Extra/Org_mode/LICENSE": "a",
            "syntaxes/02_Extra/Lean/inner/LICENSE.md": "`b`",
            "syntaxes/01_Packages/ada/LICENSE-1": "c",
            "syntaxes/01_Packages/ada/LICENSE-2": "d",
            "themes/Nord/LICENSE": "e",
        }
        text = "".join(f"{path}\0{text}\0" for path, text in listing.items())
        curator, syntaxes, schemes = licences.highlighting_groups(text)
        self.assertEqual(curator.parts, (licences.CURATOR,))
        markdown = (Paragraph((Span("b", is_code=True),)),)
        expected = (
            Part("ada", (plain("c"), plain("d"))),
            Part("Lean / inner", (markdown,)),
            Part("Org mode", (plain("a"),)),
        )
        self.assertEqual(syntaxes, Group("Syntaxes", expected))
        self.assertEqual(schemes, Group("Colour schemes", (Part("Nord", (plain("e"),)),)))

    def test_a_listing_that_is_cut_off_is_refused(self) -> None:
        for listing in (
            "themes/Nord/LICENSE\0a",
            "themes/Nord/LICENSE\0",
            "fonts/a/LICENSE\0a\0",
            "themes/LICENSE\0a\0",
        ):
            with self.subTest(listing), self.assertRaises(LicenceError):
                licences.highlighting_groups(listing)
