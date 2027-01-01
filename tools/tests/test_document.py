"""What is left of a licence text once its format is taken apart."""

from __future__ import annotations

import unittest

from lib import document
from lib.document import DocumentError, Heading, Item, Paragraph, Preformatted, Span


def paragraph(text: str) -> Paragraph:
    return Paragraph((Span(text),))


class Markdown(unittest.TestCase):
    def assert_blocks(self, text: str, *expected: document.Block) -> None:
        self.assertEqual(document.read("LICENSE.md", text), expected)

    def test_the_markup_becomes_blocks(self) -> None:
        text = "Title\n=====\n\n## Part `a`\n\none\ntwo `code` *three* **four**\n\n```\n  <b>\n    c\n```\n"
        spans = (Span("one two "), Span("code", is_code=True), Span(" three four"))
        self.assert_blocks(
            text, Heading(1, "Title"), Heading(2, "Part a"), Paragraph(spans), Preformatted("  <b>\n    c")
        )

    def test_an_item_has_the_marker_that_a_reader_expects(self) -> None:
        text = "3. three\n\n   more\n   * inner\n4. four\n\nafter"
        self.assert_blocks(
            text,
            Item(1, "3.", (Span("three"),)),
            Item(1, "", (Span("more"),)),
            Item(2, "•", (Span("inner"),)),
            Item(1, "4.", (Span("four"),)),
            paragraph("after"),
        )

    def test_a_link_keeps_an_address_that_can_be_opened(self) -> None:
        for link, expected in {
            "[text](https://example.com)": "text (https://example.com)",
            "[http://example.com](http://example.com)": "http://example.com",
            "<https://example.com>": "https://example.com",
            "[LICENSE-MIT](LICENSE-MIT)": "LICENSE-MIT",
            "[Jane](mailto:jane@example.com)": "Jane (jane@example.com)",
            "<jane@example.com>": "jane@example.com",
        }.items():
            with self.subTest(link):
                self.assert_blocks(f"see {link}.", paragraph(f"see {expected}."))

    def test_html_is_reduced_to_its_text(self) -> None:
        self.assert_blocks('a <b onclick="x()">b</b><BR/>c &amp; d<!-- e -->', paragraph("a b\nc & d"))
        self.assert_blocks("<div>\n  some <i>text</i> &lt;\n<style>p {}</style></div>", paragraph("some text <"))
        self.assert_blocks("<p>one</p><p>two</p>", paragraph("one\ntwo"))
        self.assert_blocks("<script>\nalert(1)\n</script>\n\nafter", paragraph("after"))

    def test_an_invisible_character_cannot_hide_behind_an_entity(self) -> None:
        self.assert_blocks("a&#8238;b&#x200B;c&#xAD;d", paragraph("abcd"))
        self.assert_blocks("<p>a&#8238;b</p>", paragraph("ab"))
        self.assert_blocks("a&#xE000;b&#x378;c", paragraph("abc"))

    def test_what_cannot_be_shown_yet_is_refused(self) -> None:
        for text in (
            "![a](https://example.com/b.png)",
            "> quoted",
            "a\n\n---\n\nb",
            "(c) Jane <jane at a.b>",
            "a <script>b()</script>",
            "| a | b |\n| - | - |\n| c | d |",
        ):
            with self.subTest(text), self.assertRaises(DocumentError):
                document.read("LICENSE.md", text)


class Formats(unittest.TestCase):
    def test_plain_text_keeps_its_lines_and_columns(self) -> None:
        text = "  Title\n\n  *one*   <LICENSE-MIT or http://example.com>\n#1\n# a comment\nparts[1](2)"
        for name in ("LICENSE", "LICENSE.txt", "LICENSE-MIT", "LICENSE-2.0"):
            with self.subTest(name):
                self.assertEqual(document.read(name, text), (Preformatted(text),))

    def test_markdown_is_recognised_without_an_extension(self) -> None:
        self.assertEqual(document.read("COPYING", "# Title"), (Heading(1, "Title"),))
        for name in ("COPYING", "LICENSE-2.0", "LICENSE.mkd"):
            with self.subTest(name):
                text = "a [b](https://example.com) c"
                self.assertEqual(document.read(name, text), (paragraph("a b (https://example.com) c"),))
        self.assertEqual(document.read("COPYING", "a [b](NOTICE)"), (paragraph("a b"),))
        self.assertEqual(document.read("COPYING", "a <b>c</b>"), (paragraph("a c"),))
        self.assertEqual(document.read("COPYING.txt", "# Title"), (Preformatted("# Title"),))

    def test_another_markup_is_refused(self) -> None:
        for name in ("LICENSE.html", "LICENSE.xhtml", "LICENSE.adoc", "LICENSE.RST"):
            with self.subTest(name), self.assertRaises(DocumentError):
                document.read(name, "text")

    def test_what_nobody_sees_is_removed(self) -> None:
        self.assertEqual(document.tidy("\n\ufeffa\tb \r\n\f\r\n\n\nc\x1b\u202ed\n\n"), "a       b\n\ncd")

    def test_the_lines_of_a_text_without_markup_are_joined(self) -> None:
        self.assertEqual(document.paragraphs("a\nb\n\nc"), (paragraph("a b"), paragraph("c")))
