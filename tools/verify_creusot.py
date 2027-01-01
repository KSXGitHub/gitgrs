#!/usr/bin/env python3
"""Prove the verified crates with Creusot."""

from __future__ import annotations

import argparse
import sys

from lib import creusot_verify, layout
from lib.console import say
from lib.run import CommandError


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--package", action="append", default=[], help="prove this crate alone; may be given more than once"
    )
    parser.add_argument("arguments", nargs="*", help="passed to `cargo creusot`, after a `--`")
    arguments = parser.parse_args()
    try:
        return creusot_verify.verify(layout.repository_root(), arguments.package, arguments.arguments)
    except CommandError as error:
        say(f"error: {error}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
