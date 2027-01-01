"""Which crates a binary is made of, and the licences that they are under."""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path, PurePath
from typing import Any

from lib import document
from lib.document import Document, DocumentError, Preformatted
from lib.notices import Group, Part


class LicenceError(Exception):
    """A crate whose licence this module cannot find."""


@dataclass(frozen=True)
class Crate:
    name: str
    version: str
    licence: str
    authors: tuple[str, ...]
    home: str
    directory: Path

    def title(self) -> str:
        return f"{self.name} {self.version}"


# Where a crate offers several licences, the first of these is taken. They are ordered by how
# little they ask for. Those that are not here are taken only when there is no choice.
PREFERRED = ("MIT", "ISC", "BSD-2-Clause", "BSD-3-Clause", "Zlib", "Apache-2.0")

# What a file is called that holds one licence of several, without `LICENSE`.
NAMES = {
    "0BSD": "0BSD",
    "APACHE": "Apache-2.0",
    "APACHE-2.0": "Apache-2.0",
    "APACHE-2.0_WITH_LLVM-EXCEPTION": "Apache-2.0 WITH LLVM-exception",
    "CC0": "CC0-1.0",
    "GPLV2": "GPL-2.0-only",
    "ISC": "ISC",
    "MIT": "MIT",
    "ZLIB": "Zlib",
}

FONT_PACKAGE = "epaint_default_fonts"
# The fonts in that package, and the file that says who made each of them.
FONTS = {
    "egui icons": "egui-icons.txt",
    "Emoji icon font": "emoji-icon-font-mit-license.txt",
    "Hack": "Hack-Regular.txt",
    "Noto Emoji": "OFL.txt",
    "Ubuntu": "UFL.txt",
}
# Licences that the package is under for the sake of its fonts.
OF_FONTS = {"OFL-1.1", "Ubuntu-font-1.0"}

# The directories that the crate of the syntaxes sorts its texts into.
HIGHLIGHTING = {"syntaxes": "Syntaxes", "themes": "Colour schemes"}
# Who chose the syntaxes and the colour schemes that are in there.
CURATOR = Part(
    "bat",
    (document.paragraphs("The collection of syntaxes and colour schemes is that of the bat project."),),
    home="https://github.com/sharkdp/bat",
)

# What a package has for its tests and its demonstrations, and the dictionaries that it has for them.
NOT_LINKED = {"benches", "examples", "tests", "vendor/en_US", "vendor/fr_FR"}

LEGAL_FILE = re.compile(r"(licen[cs]e|copying|notice|unlicense|copyright)", re.IGNORECASE)
TAGGED_FILE = re.compile(r"LICEN[CS]E[-_](.+?)(\.MD|\.TXT)?")

MIT = """\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and \
associated documentation files (the "Software"), to deal in the Software without restriction, including \
without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell \
copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the \
following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial \
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT \
LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO \
EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER \
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR \
THE USE OR OTHER DEALINGS IN THE SOFTWARE."""

# What is linked in without being a crate, who made it, and where it comes from.
NO_CRATES = {
    "Standard library of Rust": ("The Rust Project Contributors", "https://github.com/rust-lang/rust"),
    "musl": ("2005-2020 Rich Felker, et al.", "https://musl.libc.org"),
}


def linked_crates(metadata: Mapping[str, Any], binary: str) -> list[Crate]:
    """The crates from elsewhere that end up in `binary`.

    `metadata` is what `cargo metadata` prints. A macro runs while the binary is built, so that
    neither it nor what it uses is in there, and the same goes for a build script.
    """
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    waiting = [key for key, package in packages.items() if package["name"] == binary and package["source"] is None]
    if not waiting:
        raise LicenceError(f"the workspace has no package {binary}")
    linked: set[str] = set()
    while waiting:
        key = waiting.pop()
        if key in linked or any("proc-macro" in target["kind"] for target in packages[key]["targets"]):
            continue
        linked.add(key)
        for dependency in nodes[key]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                waiting.append(dependency["pkg"])
    found = [_crate(packages[key]) for key in linked if packages[key]["source"] is not None]
    return sorted(found, key=lambda crate: (crate.name, crate.version))


def _crate(package: Mapping[str, Any]) -> Crate:
    return Crate(
        name=package["name"],
        version=package["version"],
        licence=package["license"] or "",
        authors=tuple(package["authors"]),
        home=package["repository"] or f"https://crates.io/crates/{package['name']}",
        directory=Path(package["manifest_path"]).parent,
    )


def chosen_licences(expression: str) -> set[str]:
    """The licences to follow out of an SPDX expression. An old one has `/` for `OR`."""
    tokens = re.findall(r"[()]|[^\s()]+", expression.replace("/", " OR "))
    tokens.reverse()
    chosen = _any_of(tokens)
    if tokens:
        raise LicenceError(f"cannot read the licence {expression!r}")
    return chosen


def _any_of(tokens: list[str]) -> set[str]:
    choices = [_all_of(tokens)]
    while tokens and tokens[-1] == "OR":
        tokens.pop()
        choices.append(_all_of(tokens))
    return min(choices, key=_cost)


def _cost(licences: set[str]) -> list[int]:
    ranks = [PREFERRED.index(licence) if licence in PREFERRED else len(PREFERRED) for licence in licences]
    return sorted(ranks, reverse=True)


def _all_of(tokens: list[str]) -> set[str]:
    chosen = _one(tokens)
    while tokens and tokens[-1] == "AND":
        tokens.pop()
        chosen |= _one(tokens)
    return chosen


def _one(tokens: list[str]) -> set[str]:
    word = tokens.pop() if tokens else ""
    if word == "(":
        chosen = _any_of(tokens)
        if not tokens or tokens.pop() != ")":
            raise LicenceError("a parenthesis in a licence does not end")
        return chosen
    if word in ("", ")", "AND", "OR", "WITH"):
        raise LicenceError(f"a licence is missing before {word!r}")
    if tokens and tokens[-1] == "WITH":
        tokens.pop()
        word = f"{word} WITH {tokens.pop() if tokens else ''}"
    return {word}


def legal_texts(crate: Crate) -> list[Document]:
    """The texts in the package of a crate, without those of the licences that are not chosen.

    The choice is that of the crate itself. What it took from others lies deeper in the package.
    """
    chosen = chosen_licences(crate.licence)
    files = sorted(file for file in crate.directory.rglob("*") if file.is_file())
    paths = [file.relative_to(crate.directory) for file in files]
    wanted = [path for path in paths if _is_legal(path) and (path.parent.name or _is_wanted(path, chosen))]
    return [read_file(crate.directory / path) for path in wanted]


def read_file(file: Path) -> Document:
    try:
        return document.read(file.name, file.read_text(encoding="utf-8", errors="replace"))
    except DocumentError as error:
        raise LicenceError(f"{file.parent.name}: {error}") from error


def _is_legal(path: Path) -> bool:
    is_linked = not any(path.is_relative_to(directory) for directory in NOT_LINKED)
    return is_linked and any(LEGAL_FILE.match(name) for name in path.parts)


def _is_wanted(file: Path, chosen: set[str]) -> bool:
    name = file.name.upper()
    if name == "UNLICENSE":
        return "Unlicense" in chosen
    tagged = TAGGED_FILE.fullmatch(name)
    licence = NAMES.get(tagged[1]) if tagged else None
    return licence is None or licence in chosen


def _standard_texts(crate: Crate, apache: Document) -> list[Document]:
    """The texts for a crate whose package has none, after a remark that says so."""
    texts = [document.paragraphs("The package has no text of its licence. This is the usual one.")]
    for licence in sorted(chosen_licences(crate.licence) - OF_FONTS):
        if licence == "MIT":
            texts.append(mit(", ".join(crate.authors) or f"the authors of {crate.name}"))
        elif licence == "Apache-2.0" and apache:
            texts.append(apache)
        else:
            raise LicenceError(f"{crate.title()} is under {licence}, and its package has no text of it")
    return texts


def mit(owners: str) -> Document:
    return document.paragraphs(f"Copyright (c) {owners}\n\n{MIT}")


def _apache_text(texts: Iterable[Document]) -> Document:
    """The copy of the Apache License that most crates have."""
    copies = Counter(text for text in texts if _is_whole_apache(text))
    return copies.most_common(1)[0][0] if copies else ()


def _is_whole_apache(text: Document) -> bool:
    match text:
        case (Preformatted(whole),):
            return whole.lstrip().startswith("Apache License") and "END OF TERMS" in whole
        case _:
            return False


def crates_group(crates: Iterable[Crate]) -> Group:
    """Every crate and its licences."""
    found = {crate: legal_texts(crate) for crate in crates}
    apache = _apache_text(text for texts in found.values() for text in texts)
    parts = [Part(name, (mit(owners),), "MIT", home) for name, (owners, home) in NO_CRATES.items()]
    for crate, texts in found.items():
        licence = " and ".join(sorted(chosen_licences(crate.licence)))
        shown = dict.fromkeys(texts or _standard_texts(crate, apache))
        parts.append(Part(crate.title(), tuple(shown), licence, crate.home))
    return Group("Libraries", tuple(parts))


def fonts_group(crates: Iterable[Crate]) -> Group:
    """The fonts in the binary, each with the text that lies beside it in the package."""
    package = next((crate for crate in crates if crate.name == FONT_PACKAGE), None)
    if package is None:
        raise LicenceError(f"{FONT_PACKAGE} is not in the binary")
    directory = package.directory / "fonts"
    texts = {file.name for file in directory.glob("*.txt")}
    if texts != set(FONTS.values()):
        raise LicenceError(f"the fonts of {package.title()} are others than those in `FONTS`")
    return Group("Fonts", tuple(Part(name, (read_file(directory / file),)) for name, file in FONTS.items()))


def highlighting_groups(listing: str) -> list[Group]:
    """The syntaxes and the colour schemes.

    `listing` has the path of a text and the text in turn, each with a NUL character after it.
    """
    fields = listing.split("\0")
    if len(fields) % 2 == 0 or fields.pop():
        raise LicenceError("the list of the syntaxes does not end")
    found: dict[str, dict[str, list[Document]]] = {title: {} for title in HIGHLIGHTING.values()}
    for path, text in zip(fields[::2], fields[1::2], strict=True):
        kind, *directories, file = PurePath(path).parts
        # The syntaxes are in directories whose number says which of them goes first.
        names = [name for name in directories if not re.match(r"\d\d_", name)]
        if kind not in HIGHLIGHTING or not names:
            raise LicenceError(f"cannot say what {path} is about")
        texts = found[HIGHLIGHTING[kind]].setdefault(" / ".join(names).replace("_", " "), [])
        texts.append(document.read(file, text))
    groups = []
    for title, parts in found.items():
        names = sorted(parts, key=str.casefold)
        groups.append(Group(title, tuple(Part(name, tuple(parts[name])) for name in names)))
    return [Group("Highlighting", (CURATOR,)), *groups]
