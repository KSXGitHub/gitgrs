#!/usr/bin/env python3
"""Write the licences of the crates in the binary into the file that the About window shows."""

from __future__ import annotations

import argparse
import json
import sys

from lib import layout
from lib.console import say
from lib.licences import LicenceError, linked_crates, notice
from lib.run import CommandError, output

BINARY = "gitgrs"
NOTICE = "lib/ui/src/about/crates.txt"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", help="the platform of the binary")
    parser.add_argument("--check", action="store_true", help="fail if the file is out of date, and leave it alone")
    options = parser.parse_args()
    root = layout.repository_root()
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", options.target]
    try:
        text = notice(linked_crates(json.loads(output(command, cwd=root)), BINARY))
    except (CommandError, LicenceError) as error:
        say(f"error: {error}")
        return 1
    file = root / NOTICE
    if not options.check:
        file.write_text(text, encoding="utf-8")
        return 0
    if not file.is_file() or file.read_text(encoding="utf-8") != text:
        say(f"error: {NOTICE} is out of date. Run `just licences` and commit it")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
