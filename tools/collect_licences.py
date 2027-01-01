#!/usr/bin/env python3
"""Write the licences of everything in the binary into the file that the About window shows."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from lib import layout, notices
from lib.console import say
from lib.licences import LicenceError, crates_group, fonts_group, highlighting_groups, linked_crates, read_file
from lib.notices import Group, Part
from lib.run import CommandError, output

BINARY = "gitgrs"
NOTICES = "lib/ui/src/about/notices.toml"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", help="the platform of the binary")
    parser.add_argument("--check", action="store_true", help="fail if the file is out of date, and leave it alone")
    options = parser.parse_args()
    root = layout.repository_root()
    try:
        text = notices.write(collect(root, options.target))
    except (CommandError, LicenceError) as error:
        say(f"error: {error}")
        return 1
    file = root / NOTICES
    if not options.check:
        file.write_text(text, encoding="utf-8")
        return 0
    if not file.is_file() or file.read_text(encoding="utf-8") != text:
        say(f"error: {NOTICES} is out of date. Run `just licences` and commit it")
        return 1
    return 0


def collect(root: Path, target: str) -> list[Group]:
    metadata = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    crates = linked_crates(json.loads(output(metadata, cwd=root)), BINARY)
    highlighting = ["cargo", "run", "--quiet", "--locked", "--package", "gitgrs-highlight", "--example", "licences"]
    return [
        Group("This program", (Part(BINARY, (read_file(root / "LICENSE.md"),), "MIT"),)),
        crates_group(crates),
        fonts_group(crates),
        *highlighting_groups(output(highlighting, cwd=root)),
    ]


if __name__ == "__main__":
    sys.exit(main())
