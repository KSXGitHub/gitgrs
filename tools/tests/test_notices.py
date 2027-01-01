"""The file that tells the About window who made what."""

from __future__ import annotations

import tomllib
import unittest

from lib import notices
from lib.document import Heading, Item, Paragraph, Preformatted, Span
from lib.notices import Group, Part


class Notices(unittest.TestCase):
    def test_what_is_written_can_be_read_back(self) -> None:
        nasty = 'a \\n "quoted" """\n  b\\'
        text = (Heading(2, 'T"'), Paragraph((Span("a\nb"), Span("c", is_code=True))), Item(1, "•", (Span("d"),)))
        groups = [
            Group("One", (Part("a", (text, (Preformatted(nasty),)), "MIT", "https://example.com"),)),
            Group("Two", (Part("b", ((Preformatted(nasty),),)),)),
        ]
        expected = {
            "groups": [
                {
                    "title": "One",
                    "parts": [{"name": "a", "licence": "MIT", "home": "https://example.com", "texts": [0, 1]}],
                },
                {"title": "Two", "parts": [{"name": "b", "texts": [1]}]},
            ],
            "texts": [
                {
                    "blocks": [
                        {"heading": {"level": 2, "text": 'T"'}},
                        {"paragraph": [{"text": "a\nb"}, {"code": "c"}]},
                        {"item": {"depth": 1, "marker": "•", "spans": [{"text": "d"}]}},
                    ]
                },
                {"blocks": [{"preformatted": nasty + "\n"}]},
            ],
        }
        self.assertEqual(tomllib.loads(notices.write(groups)), expected)
