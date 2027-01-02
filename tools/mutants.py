#!/usr/bin/env python3
"""Mutate the code, and list in `mutants.out` what no test notices.

What follows `--` goes to `cargo mutants`, as in `mutants.py master..HEAD -- --shard 0/4`.
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from pathlib import Path

from lib import aliases, layout
from lib.console import say
from lib.run import CommandError, output, run


def copy_tree(root: Path, copy: Path) -> set[str]:
    """Copy what git knows or could add, with the aliases of `Result` spelled out. Returns their names."""
    listed = output(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=root)
    files = [name for name in listed.split("\0") if name and (root / name).is_file()]
    sources = {name: (root / name).read_text(encoding="utf-8") for name in files if name.endswith(".rs")}
    names = aliases.alias_names(sources.values())
    for name in files:
        (copy / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / name, copy / name)
    for name, source in sources.items():
        (copy / name).write_text(aliases.spell_out(source, names), encoding="utf-8")
    return names


def split_options(arguments: list[str]) -> tuple[list[str], list[str]]:
    """What comes before `--`, and what comes after it."""
    end = arguments.index("--") if "--" in arguments else len(arguments)
    return arguments[:end], arguments[end + 1 :]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("range", nargs="?", default=None, help="what `git diff` takes; the whole workspace without it")
    own, options = split_options(sys.argv[1:])
    arguments = parser.parse_args(own)
    root = layout.repository_root()
    try:
        with tempfile.TemporaryDirectory(prefix="gitgrs-mutants-") as directory:
            copy = Path(directory, "gitgrs")
            names = copy_tree(root, copy)
            command: list[str | Path] = ["cargo", "mutants", "--workspace", "--output", root]
            if arguments.range is not None:
                diff = Path(directory, "range.diff")
                added = output(["git", "diff", "--no-color", "--no-ext-diff", arguments.range, "--", "*.rs"], cwd=root)
                diff.write_text(aliases.spell_out(added, names), encoding="utf-8")
                command += ["--in-diff", diff]
            run([*command, *options], cwd=copy)
    except (CommandError, OSError) as error:
        say(f"error: {error}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
