#!/usr/bin/env python3
"""Write a version into `Cargo.toml` and `Cargo.lock`."""

from __future__ import annotations

import argparse
import sys

from lib import layout, version
from lib.console import say
from lib.run import CommandError, run


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    chosen: str = parser.parse_args().version
    root = layout.repository_root()
    manifest = root / version.MANIFEST
    try:
        manifest.write_text(version.with_version(manifest.read_text(encoding="utf-8"), chosen), encoding="utf-8")
        run(["cargo", "update", "--workspace", "--offline"], cwd=root)
    except (version.VersionError, CommandError) as error:
        say(f"error: {error}")
        return 1
    say(f"commit both files with the message {chosen}, then tag that commit {chosen}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
