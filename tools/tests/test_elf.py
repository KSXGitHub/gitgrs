"""Telling a standalone binary from one that needs the dynamic loader."""

from __future__ import annotations

import struct
import unittest

from lib import elf

BASE = 0x1000
TABLE = elf.HEADER.size


def build(*, interpreter: str | None = None, libraries: tuple[str, ...] = (), dynamic: bool = False) -> bytes:
    """A file with one loaded segment, and the headers the arguments ask for."""
    strings = b"\0" + b"".join(name.encode() + b"\0" for name in libraries)
    count = 1 + (interpreter is not None) + dynamic
    body_start = TABLE + count * elf.PROGRAM_HEADER.size
    interpreter_bytes = (interpreter or "").encode() + b"\0"
    strings_start = body_start + len(interpreter_bytes)
    dynamic_start = strings_start + len(strings)

    entries = []
    offset = 1
    for name in libraries:
        entries.append((elf.DT_NEEDED, offset))
        offset += len(name) + 1
    entries += [(elf.DT_STRTAB, BASE + strings_start), (elf.DT_NULL, 0), (elf.DT_NEEDED, 99)]
    dynamic_bytes = b"".join(elf.DYNAMIC_ENTRY.pack(*entry) for entry in entries)
    total = dynamic_start + len(dynamic_bytes)

    def segment(kind: int, start: int, size: int) -> bytes:
        return elf.PROGRAM_HEADER.pack(kind, 0, start, BASE + start, 0, size, size, 0)

    headers = segment(elf.PT_LOAD, 0, total)
    if interpreter is not None:
        headers += segment(elf.PT_INTERP, body_start, len(interpreter_bytes))
    if dynamic:
        headers += segment(elf.PT_DYNAMIC, dynamic_start, len(dynamic_bytes))
    identity = elf.MAGIC.ljust(16, b"\0")
    header = elf.HEADER.pack(identity, 3, 62, 1, 0, TABLE, 0, 0, TABLE, elf.PROGRAM_HEADER.size, count, 0, 0, 0)
    return header + headers + interpreter_bytes + strings + dynamic_bytes


class LoaderRequests(unittest.TestCase):
    def test_a_static_file_asks_for_nothing(self) -> None:
        self.assertEqual(elf.loader_requests(build()), [])

    def test_a_static_pie_has_a_dynamic_segment_and_asks_for_nothing(self) -> None:
        self.assertEqual(elf.loader_requests(build(dynamic=True)), [])

    def test_names_the_interpreter_and_every_library(self) -> None:
        data = build(interpreter="/lib64/ld.so", libraries=("libc.so.6", "libgit2.so"), dynamic=True)
        self.assertEqual(
            elf.loader_requests(data), ["interpreter /lib64/ld.so", "library libc.so.6", "library libgit2.so"]
        )

    def test_refuses_what_it_cannot_read(self) -> None:
        whole = build(libraries=("libc.so.6",), dynamic=True)
        for data in (b"", b"#!/bin/sh\n", whole[: elf.HEADER.size + 10], struct.pack("<16s", elf.MAGIC)):
            with self.subTest(data[:8]), self.assertRaises(elf.ElfError):
                elf.loader_requests(data)
