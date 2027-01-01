#!/usr/bin/env python3
"""Create the GitHub Release of a tag and upload every file of a directory."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from lib.console import say
from lib.run import CommandError, run
from lib.version import VersionError

from lib import release_assets


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ref", help="the tag, or the refs/tags/... ref")
    parser.add_argument("assets", type=Path, help="the directory whose files are uploaded")
    arguments = parser.parse_args()
    try:
        run(release_assets.publish_command(arguments.ref, sorted(arguments.assets.iterdir())))
    except (CommandError, OSError, VersionError) as error:
        say(f"error: {error}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
