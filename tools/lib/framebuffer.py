"""Reading the screen of Xvfb, which keeps it in a file in the XWD format, and writing it as
a PNG."""

from __future__ import annotations

import struct
import zlib
from dataclasses import dataclass

# The header is a row of big-endian words. These are the ones a picture needs, by position.
HEADER_SIZE, WIDTH, HEIGHT = 0, 4, 5
BYTE_ORDER, BITS_PER_PIXEL, BYTES_PER_LINE = 7, 11, 12
RED_MASK, GREEN_MASK, BLUE_MASK = 14, 15, 16
COLOUR_COUNT = 19
WORDS = 25
COLOUR_SIZE = 12


class FramebufferError(Exception):
    """A screen that is no picture this module can read."""


@dataclass(frozen=True)
class Picture:
    """Rows of red, green and blue bytes."""

    width: int
    height: int
    pixels: bytes


def read_xwd(dump: bytes) -> Picture:
    """Read a screen of 32 bits per pixel, which is what Xvfb has at a depth of 24."""
    if len(dump) < WORDS * 4:
        raise FramebufferError("the screen has no header")
    header = struct.unpack(f">{WORDS}I", dump[: WORDS * 4])
    masks = (header[RED_MASK], header[GREEN_MASK], header[BLUE_MASK])
    if header[BITS_PER_PIXEL] != 32 or masks != (0xFF0000, 0xFF00, 0xFF):
        raise FramebufferError("the screen has pixels of another kind")
    width, height, stride = (header[index] for index in (WIDTH, HEIGHT, BYTES_PER_LINE))
    start = header[HEADER_SIZE] + header[COLOUR_COUNT] * COLOUR_SIZE
    if len(dump) < start + stride * height:
        raise FramebufferError("the screen is cut short")
    # Where a pixel keeps its red, green and blue byte.
    places = (1, 2, 3) if header[BYTE_ORDER] else (2, 1, 0)
    pixels = bytearray(width * height * 3)
    for row in range(height):
        first = start + row * stride
        line = dump[first : first + width * 4]
        target = slice(row * width * 3, (row + 1) * width * 3)
        colours = bytearray(width * 3)
        for channel, place in enumerate(places):
            colours[channel::3] = line[place::4]
        pixels[target] = colours
    return Picture(width, height, bytes(pixels))


def write_png(picture: Picture) -> bytes:
    """Encode a picture as a PNG."""
    stride = picture.width * 3
    rows = (b"\0" + picture.pixels[row * stride : (row + 1) * stride] for row in range(picture.height))
    # 8 bits per channel, in red, green and blue, and nothing out of the ordinary.
    shape = struct.pack(">IIBBBBB", picture.width, picture.height, 8, 2, 0, 0, 0)
    return b"".join(
        (
            b"\x89PNG\r\n\x1a\n",
            _chunk(b"IHDR", shape),
            _chunk(b"IDAT", zlib.compress(b"".join(rows))),
            _chunk(b"IEND", b""),
        )
    )


def _chunk(kind: bytes, content: bytes) -> bytes:
    checksum = zlib.crc32(kind + content)
    return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", checksum)
