"""Finding the lines that no test ran, in an lcov report."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from pathlib import Path
from string import digits

from .take import take_literal, take_while

Lines = dict[str, set[int]]


def unrun_lines(report: str) -> Lines:
    """The lines of each file that the report counts as never run."""
    unrun: Lines = {}
    current: set[int] = set()
    for line in report.splitlines():
        if path := take_literal(line, "SF:"):
            current = unrun.setdefault(path[1], set())
        elif counts := take_literal(line, "DA:"):
            number, _, hits = counts[1].partition(",")
            if hits == "0":
                current.add(int(number))
    return unrun


def added_lines(diff: str) -> Lines:
    """The lines each file gains, in a diff made with `--unified=0 --no-prefix`."""
    added: Lines = {}
    current: set[int] = set()
    for line in diff.splitlines():
        if path := take_literal(line, "+++ "):
            current = added.setdefault(path[1], set())
        elif header := take_literal(line, "@@ "):
            current.update(take_target(header[1].partition("+")[2]))
    return added


def take_target(text: str) -> range:
    """The lines that `12,3` or `12` names at the start of `text`, or none."""
    first = take_while(text, digits)
    if first is None:
        return range(0)
    comma = take_literal(first[1], ",")
    count = take_while(comma[1], digits) if comma else None
    start = int(first[0])
    return range(start, start + (int(count[0]) if count else 1))


def runs(lines: Iterable[int]) -> list[tuple[int, int]]:
    """Consecutive lines as first and last."""
    found: list[tuple[int, int]] = []
    for line in sorted(lines):
        if found and found[-1][1] + 1 == line:
            found[-1] = (found[-1][0], line)
        else:
            found.append((line, line))
    return found


def holes(unrun: Lines, root: Path, added: Mapping[str, set[int]] | None) -> list[str]:
    """One `path:first-last` for each run of unrun lines, among `added` if given."""
    found: list[str] = []
    for path, lines in sorted(unrun.items()):
        relative = Path(path).relative_to(root).as_posix() if Path(path).is_relative_to(root) else path
        wanted = lines if added is None else lines & added.get(relative, set())
        found.extend(
            f"{relative}:{first}" if first == last else f"{relative}:{first}-{last}" for first, last in runs(wanted)
        )
    return found
