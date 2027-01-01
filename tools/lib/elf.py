"""Reading what a 64-bit little-endian ELF file asks the dynamic loader for."""

from __future__ import annotations

import struct
from dataclasses import dataclass

MAGIC = b"\x7fELF\x02\x01"
HEADER = struct.Struct("<16sHHIQQQIHHHHHH")
PROGRAM_HEADER = struct.Struct("<IIQQQQQQ")
DYNAMIC_ENTRY = struct.Struct("<qQ")

PT_LOAD = 1
PT_DYNAMIC = 2
PT_INTERP = 3
DT_NULL = 0
DT_NEEDED = 1
DT_STRTAB = 5


class ElfError(Exception):
    """A file that is not the kind of ELF file this module reads."""


@dataclass(frozen=True)
class Segment:
    kind: int
    offset: int
    address: int
    size: int


def _segments(data: bytes) -> list[Segment]:
    if not data.startswith(MAGIC):
        raise ElfError("not a 64-bit little-endian ELF file")
    header = HEADER.unpack_from(data)
    table, entry_size, count = header[5], header[9], header[10]
    segments = []
    for index in range(count):
        kind, _flags, offset, address, _physical, size, _memory, _align = PROGRAM_HEADER.unpack_from(
            data, table + index * entry_size
        )
        segments.append(Segment(kind, offset, address, size))
    return segments


def _string(data: bytes, offset: int) -> str:
    return data[offset : data.index(b"\0", offset)].decode("utf-8", "replace")


def _file_offset(segments: list[Segment], address: int) -> int:
    for segment in segments:
        if segment.kind == PT_LOAD and segment.address <= address < segment.address + segment.size:
            return address - segment.address + segment.offset
    raise ElfError(f"address {address:#x} is in no loaded segment")


def loader_requests(data: bytes) -> list[str]:
    """The interpreter and every shared library the file names. Empty when it is standalone."""
    try:
        segments = _segments(data)
        requests = [f"interpreter {_string(data, segment.offset)}" for segment in segments if segment.kind == PT_INTERP]
        for segment in segments:
            if segment.kind != PT_DYNAMIC:
                continue
            entries = []
            for tag, value in DYNAMIC_ENTRY.iter_unpack(data[segment.offset : segment.offset + segment.size]):
                if tag == DT_NULL:
                    break
                entries.append((tag, value))
            names = [value for tag, value in entries if tag == DT_NEEDED]
            if not names:
                continue
            strings = _file_offset(segments, next(value for tag, value in entries if tag == DT_STRTAB))
            requests.extend(f"library {_string(data, strings + name)}" for name in names)
    except (struct.error, ValueError, StopIteration) as error:
        raise ElfError(f"truncated or malformed: {error}") from error
    return requests
