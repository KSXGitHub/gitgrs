"""Licence texts of any format, as the blocks that the About window can draw.

The window knows no format of its own. Whatever a text is written in is taken apart here, and
what has no place on a screen does not get through: HTML, control characters, and the invisible
characters that change the order of others.
"""

from __future__ import annotations

import re
import unicodedata
from collections.abc import Iterator, Sequence
from dataclasses import dataclass
from html.parser import HTMLParser
from pathlib import PurePath

from markdown_it import MarkdownIt
from markdown_it.token import Token


class DocumentError(Exception):
    """A text in a format that this module cannot read."""


@dataclass(frozen=True)
class Span:
    text: str
    is_code: bool = False


@dataclass(frozen=True)
class Heading:
    level: int
    text: str


@dataclass(frozen=True)
class Paragraph:
    spans: tuple[Span, ...]


@dataclass(frozen=True)
class Item:
    """A paragraph in a list. Only the first one of an item has a marker."""

    depth: int
    marker: str
    spans: tuple[Span, ...]


@dataclass(frozen=True)
class Preformatted:
    """Text whose lines and columns matter."""

    text: str


Block = Heading | Paragraph | Item | Preformatted
Document = tuple[Block, ...]

MARKDOWN = {".md", ".markdown"}
# Formats with a markup that would end up on the screen.
UNREADABLE = {".adoc", ".asciidoc", ".htm", ".html", ".org", ".rst", ".rtf", ".tex", ".xhtml"}

# What plain text does not have. `parts[1](2)` is no link. The name of a file in markdown need not say so.
MARKUP = re.compile(r"\A\s*#{1,6} \S|\[[^\]\n]+\]\([^)\s]{4,}\)|</[a-z][a-z0-9]*>", re.IGNORECASE)

# The elements that a text may have within a paragraph. Without the others something could be
# missing: a script has no text to show, and `<jane at example.com>` looks like an element.
INLINE = {"a", "abbr", "b", "big", "center", "cite", "code", "em", "font", "i", "kbd", "small", "span", "strong", "sub"}
INLINE |= {"sup", "tt", "u"}


def read(name: str, text: str) -> Document:
    """The blocks of a text from a file of this name."""
    suffix = PurePath(name).suffix.lower()
    if suffix in UNREADABLE:
        raise DocumentError(f"{name}: there is no way to show a {suffix} file yet")
    text = tidy(text)
    if suffix in MARKDOWN or (suffix != ".txt" and MARKUP.search(text)):
        return tuple(_blocks(MarkdownIt().enable("table").parse(text)))
    return (Preformatted(text),)


def paragraphs(text: str) -> Document:
    """The blocks of a text that has an empty line between its paragraphs, and no markup."""
    return tuple(Paragraph((Span(" ".join(one.split())),)) for one in text.split("\n\n"))


def tidy(text: str) -> str:
    """The text without what nobody sees, so that two copies of it are more often the same."""
    lines = [_visible(line).expandtabs().rstrip() for line in text.splitlines()]
    return re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip("\n")


# Control and format characters, and those that no font knows: private ones and unassigned ones.
INVISIBLE = {"Cc", "Cf", "Cn", "Co"}


def _visible(text: str) -> str:
    return "".join(
        character for character in text if character == "\t" or unicodedata.category(character) not in INVISIBLE
    )


def _blocks(tokens: Sequence[Token]) -> Iterator[Block]:
    markers: list[str] = []
    counters: list[int] = []
    heading = 0
    for token in tokens:
        match token.type:
            case "heading_open":
                heading = int(token.tag.removeprefix("h"))
            case "heading_close":
                heading = 0
            case "bullet_list_open":
                counters.append(-1)
            case "ordered_list_open":
                counters.append(int(token.attrs.get("start", 1)))
            case "bullet_list_close" | "ordered_list_close":
                counters.pop()
            case "list_item_open":
                markers.append("•" if counters[-1] < 0 else f"{counters[-1]}{token.markup}")
                counters[-1] += 1 if counters[-1] >= 0 else 0
            case "list_item_close":
                markers.pop()
            case "fence" | "code_block":
                yield Preformatted(token.content.rstrip("\n"))
            case "html_block":
                if text := _text_of_html(token.content):
                    yield Paragraph((Span(text),))
            case "inline":
                spans = _spans(token.children or [])
                if heading:
                    yield Heading(heading, "".join(span.text for span in spans))
                elif markers and spans:
                    yield Item(len(markers), markers[-1], spans)
                    markers[-1] = ""
                elif spans:
                    yield Paragraph(spans)
            case "paragraph_open" | "paragraph_close":
                pass
            case other:
                raise DocumentError(f"there is no way to show a {other} of markdown yet")


def _spans(tokens: Sequence[Token]) -> tuple[Span, ...]:
    """The pieces of a paragraph. A link becomes its text, and its address where that says more."""
    spans: list[Span] = []
    addresses: list[str] = []
    for token in tokens:
        text = ""
        match token.type:
            case "text":
                # An entity such as `&#8238;` is a character only now.
                text = _visible(token.content)
            case "softbreak":
                text = " "
            case "hardbreak":
                text = "\n"
            case "code_inline":
                spans.append(Span(token.content, is_code=True))
            case "html_inline":
                text = _text_of_tag(token.content)
            case "link_open":
                addresses.append(str(token.attrs.get("href", "")))
            case "link_close":
                address = addresses.pop()
                is_useful = address.startswith(("http://", "https://", "mailto:"))
                address = address.removeprefix("mailto:")
                is_shown = spans and spans[-1].text.endswith(address)
                text = f" ({address})" if is_useful and not is_shown else ""
            case "em_open" | "em_close" | "strong_open" | "strong_close":
                pass
            case other:
                raise DocumentError(f"there is no way to show a {other} of markdown yet")
        if text and spans and not spans[-1].is_code:
            spans[-1] = Span(spans[-1].text + text)
        elif text:
            spans.append(Span(text))
    return tuple(spans)


def _text_of_tag(tag: str) -> str:
    """What a reader sees of a tag within a paragraph."""
    name = re.match(r"</?([a-z][a-z0-9]*)", tag, re.IGNORECASE)
    if name and name[1].lower() == "br":
        return "\n"
    if name and name[1].lower() not in INLINE:
        raise DocumentError(f"there is no way to show {tag} yet")
    return ""


class _TextOfHtml(HTMLParser):
    """Keeps what a browser would show, and nothing of the markup."""

    HIDDEN = ("script", "style", "template", "title")

    def __init__(self) -> None:
        super().__init__()
        self.pieces: list[str] = []
        self.hidden = 0

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag in self.HIDDEN:
            self.hidden += 1
        elif tag == "br":
            self.pieces.append("\n")

    def handle_endtag(self, tag: str) -> None:
        if tag in self.HIDDEN and self.hidden:
            self.hidden -= 1
        elif tag not in INLINE:
            self.pieces.append("\n")

    def handle_data(self, data: str) -> None:
        if not self.hidden:
            self.pieces.append(data)


def _text_of_html(html: str) -> str:
    parser = _TextOfHtml()
    parser.feed(html)
    parser.close()
    return tidy("".join(parser.pieces)).strip()
