"""Reading the screen of Xvfb, and writing it as a PNG."""

from __future__ import annotations

import struct
import unittest
import zlib

from lib.framebuffer import FramebufferError, Picture, read_xwd, write_png

# Two rows of two pixels, and one more at the end of each row that is not shown.
COLOURS = [[(1, 2, 3), (4, 5, 6)], [(7, 8, 9), (250, 251, 252)]]
PICTURE = Picture(2, 2, bytes([1, 2, 3, 4, 5, 6, 7, 8, 9, 250, 251, 252]))


def dump(*, big_endian: bool, bits: int = 32, red: int = 0xFF0000) -> bytes:
    """Write a screen as Xvfb does, with a name and a colour that say nothing."""
    name, colours = b"Xvfb\0\0\0\0", bytes(12)
    header = [0] * 25
    header[0] = len(header) * 4 + len(name)
    header[4], header[5] = 2, 2
    header[7], header[11], header[12] = int(big_endian), bits, 12
    header[14:17] = [red, 0xFF00, 0xFF]
    header[19] = 1
    rows = [[*row, (99, 99, 99)] for row in COLOURS]
    pixels = b"".join(
        bytes([0, *colour]) if big_endian else bytes([*reversed(colour), 0]) for row in rows for colour in row
    )
    return struct.pack(">25I", *header) + name + colours + pixels


class ReadXwd(unittest.TestCase):
    def test_either_order_of_bytes_gives_the_same_picture(self) -> None:
        for big_endian in (False, True):
            with self.subTest(big_endian=big_endian):
                self.assertEqual(read_xwd(dump(big_endian=big_endian)), PICTURE)

    def test_what_is_no_such_screen_is_refused(self) -> None:
        whole = dump(big_endian=False)
        for broken in (
            b"",
            whole[:-1],
            dump(big_endian=False, bits=16),
            dump(big_endian=False, red=0xFF),
        ):
            with self.subTest(length=len(broken)), self.assertRaises(FramebufferError):
                read_xwd(broken)


class WritePng(unittest.TestCase):
    def test_the_chunks_hold_the_picture(self) -> None:
        png = write_png(PICTURE)
        self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
        chunks = {}
        rest = png[8:]
        while rest:
            (length,) = struct.unpack(">I", rest[:4])
            kind, content = rest[4:8], rest[8 : 8 + length]
            checksum = struct.pack(">I", zlib.crc32(kind + content))
            self.assertEqual(rest[8 + length : 12 + length], checksum)
            chunks[kind] = content
            rest = rest[12 + length :]
        self.assertEqual(list(chunks), [b"IHDR", b"IDAT", b"IEND"])
        self.assertEqual(chunks[b"IHDR"], struct.pack(">IIBBBBB", 2, 2, 8, 2, 0, 0, 0))
        rows = b"\0" + PICTURE.pixels[:6] + b"\0" + PICTURE.pixels[6:]
        self.assertEqual(zlib.decompress(chunks[b"IDAT"]), rows)


if __name__ == "__main__":
    unittest.main()
