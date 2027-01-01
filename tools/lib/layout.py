"""Where things are in this checkout."""

from __future__ import annotations

from pathlib import Path

from .version import MANIFEST


class LayoutError(Exception):
    """A checkout that is not where this module expects it."""


def repository_root() -> Path:
    """The checkout this module lives in, found by climbing out of `tools/lib`."""
    root = Path(__file__).resolve().parents[2]
    if not (root / MANIFEST).is_file():
        raise LayoutError(f"{root} holds no {MANIFEST}")
    return root
