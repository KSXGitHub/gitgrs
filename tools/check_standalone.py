#!/usr/bin/env python3
"""Fail unless a binary runs without an interpreter or a shared library."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from lib import elf
from lib.console import say


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    binary: Path = parser.parse_args().binary
    try:
        requests = elf.loader_requests(binary.read_bytes())
    except (OSError, elf.ElfError) as error:
        say(f"error: {binary}: {error}")
        return 1
    for request in requests:
        say(f"error: {binary} asks the loader for {request}")
    if not requests:
        say(f"{binary} is standalone")
    return 1 if requests else 0


if __name__ == "__main__":
    sys.exit(main())
