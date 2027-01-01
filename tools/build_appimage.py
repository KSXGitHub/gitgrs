#!/usr/bin/env python3
"""Build an AppImage of the release binary."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from lib import appimage, layout
from lib.console import say
from lib.download import DownloadError
from lib.run import CommandError
from lib.version import MANIFEST, VersionError, manifest_version


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("destination", type=Path, help="the AppImage to write")
    arguments = parser.parse_args()
    root = layout.repository_root()
    try:
        version = manifest_version((root / MANIFEST).read_text(encoding="utf-8"))
        appimage.build(arguments.binary, root / "assets", version, arguments.destination, root / ".dev-tools/appimage")
    except (CommandError, DownloadError, OSError, VersionError) as error:
        say(f"error: {error}")
        return 1
    say(f"{arguments.destination} is ready")
    return 0


if __name__ == "__main__":
    sys.exit(main())
