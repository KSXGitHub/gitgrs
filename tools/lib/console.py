"""Writing to the person running the command.

Narration goes to stderr. stdout carries only what another program consumes, so
a caller can redirect it without catching commentary. Ruff's `T20` rules reject
`print`, which keeps either channel from being chosen by accident.
"""

from __future__ import annotations

import sys


def say(message: str = "") -> None:
    """Tell the person something. Never the program reading stdout."""
    sys.stderr.write(f"{message}\n")
    sys.stderr.flush()
