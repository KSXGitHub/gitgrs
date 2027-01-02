"""Spelling out the aliases of `Result`, so that `cargo mutants` sees through them.

`cargo mutants` knows a `Result` by the last name of its path. For a function that
returns `GitResult<T>`, it writes `GitResult::new()`, which does not compile. Here
the alias becomes a module with a type called `Result` in it, so that the function
returns `GitResult::Result<T>`. Imports of the alias still work, and every line
keeps its number.
"""

from __future__ import annotations

import re
from collections.abc import Iterable, Set

DEFINITION = re.compile(
    r"(?P<indent>[ +-]?\s*)(?P<visibility>pub(\([^)]*\))? )?type (?P<name>\w+)<(?P<parameters>[^=]*)> = "
    r"Result<(?P<arguments>.*)>;"
)
"""A line of Rust, or of a diff of it, that defines an alias."""


def alias_names(sources: Iterable[str]) -> set[str]:
    """The aliases of `Result` that the sources define."""
    lines = (line for source in sources for line in source.splitlines())
    return {found["name"] for line in lines if (found := DEFINITION.fullmatch(line))}


def spell_out(text: str, names: Set[str]) -> str:
    """Write `Alias::Result<T>` for each `Alias<T>`, in Rust or in a diff of it."""
    return "".join(spell_out_line(line, names) for line in text.splitlines(keepends=True))


def spell_out_line(line: str, names: Set[str]) -> str:
    found = DEFINITION.fullmatch(line.rstrip("\n"))
    if found is None:
        for name in names:
            line = re.sub(rf"\b{name}<", f"{name}::Result<", line)
        return line
    content = (
        "use super::*; pub use core::result::Result::{Err, Ok}; "
        f"pub type Result<{found['parameters']}> = core::result::Result<{found['arguments']}>;"
    )
    return (
        f"{found['indent']}#[allow(non_snake_case, unused_imports)] "
        f"{found['visibility'] or ''}mod {found['name']} {{ {content} }}\n"
    )
