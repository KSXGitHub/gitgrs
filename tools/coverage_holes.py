#!/usr/bin/env python3
"""Print the lines that no test ran, among those a range of commits adds."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from lib import coverage, layout
from lib.console import say
from lib.run import CommandError, output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path, help="an lcov report")
    parser.add_argument("range", nargs="?", default=None, help="what `git diff` takes; the whole workspace without it")
    arguments = parser.parse_args()
    root = layout.repository_root()
    added = None
    try:
        if arguments.range is not None:
            diff = ["git", "diff", "--unified=0", "--no-prefix", "--no-color", "--no-ext-diff", arguments.range]
            added = coverage.added_lines(output([*diff, "--", "*.rs"], cwd=root))
        unrun = coverage.unrun_lines(arguments.report.read_text(encoding="utf-8"))
    except (CommandError, OSError) as error:
        say(f"error: {error}")
        return 1
    if not unrun:
        say(f"error: {arguments.report} names no file")
        return 1
    for hole in coverage.holes(unrun, root, added):
        sys.stdout.write(f"{hole}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
