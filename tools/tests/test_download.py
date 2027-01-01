"""Downloads that fail halfway."""

from __future__ import annotations

import hashlib
import unittest
from http.client import IncompleteRead
from io import BytesIO
from unittest.mock import patch

from lib import download
from lib.download import DownloadError, Pinned

DATA = b"the whole file"
PINNED = Pinned("https://example.com/file", hashlib.sha256(DATA).hexdigest())


class Broken(BytesIO):
    """A connection that closes too early."""

    def read(self, _size: int | None = -1) -> bytes:
        raise IncompleteRead(DATA[:3], len(DATA) - 3)


class Obtain(unittest.TestCase):
    def test_a_connection_that_breaks_is_tried_again(self) -> None:
        with patch("urllib.request.urlopen", side_effect=[Broken(), TimeoutError(), BytesIO(DATA)]):
            self.assertEqual(download.obtain(PINNED, None), DATA)

    def test_it_gives_up_with_an_error_that_names_the_file(self) -> None:
        with (
            patch("urllib.request.urlopen", side_effect=lambda *_, **__: Broken()) as opened,
            self.assertRaisesRegex(DownloadError, PINNED.url),
        ):
            download.obtain(PINNED, None)
        self.assertEqual(opened.call_count, download.ATTEMPTS)

    def test_a_file_that_is_not_the_pinned_one_is_refused(self) -> None:
        with (
            patch("urllib.request.urlopen", side_effect=[BytesIO(b"another file")]),
            self.assertRaisesRegex(DownloadError, "pinned"),
        ):
            download.obtain(PINNED, None)
