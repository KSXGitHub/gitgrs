#!/usr/bin/env python3
"""Collect the files of a release: the binary, its AppImage and their checksums."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from lib import release_assets
from lib.console import say


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("target", help="the target triple that the binary was built for")
    parser.add_argument("appimage", type=Path)
    parser.add_argument("destination", type=Path, help="the directory to empty and fill")
    arguments = parser.parse_args()
    try:
        assets = release_assets.collect(arguments.binary, arguments.target, arguments.appimage, arguments.destination)
    except OSError as error:
        say(f"error: {error}")
        return 1
    for asset in assets:
        say(f"{asset} is ready, with its checksum beside it")
    return 0


if __name__ == "__main__":
    sys.exit(main())
