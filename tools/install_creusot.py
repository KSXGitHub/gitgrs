#!/usr/bin/env python3
"""Install the pinned Creusot release, its nightly toolchain and its solvers."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from lib import creusot_install
from lib.console import say
from lib.download import DownloadError
from lib.run import CommandError


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--downloads", type=Path, default=None, help="keep each verified download here, and reuse it")
    arguments = parser.parse_args()
    try:
        programs = creusot_install.install(arguments.downloads)
    except (DownloadError, CommandError) as error:
        say(f"error: {error}")
        return 1
    say(f"`just verify` finds it; for `cargo creusot` itself, put {programs} on PATH")
    return 0


if __name__ == "__main__":
    sys.exit(main())
