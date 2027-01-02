"""What `cargo mutants` is given in place of an alias of `Result`."""

from __future__ import annotations

import unittest

from lib import aliases

SOURCE = """use crate::GitResult;

pub type GitResult<Value> = Result<Value, GitError>;
type Run = dyn Fn() -> GitResult<()>;

fn read() -> GitResult<Vec<JobResult<(), Error>>> {
    GitResult::Err(MyGitResult::<()>::new())
}
"""

SPELLED_OUT = """use crate::GitResult;

#[allow(non_snake_case, unused_imports)] pub mod GitResult { use super::*; \
pub use core::result::Result::{Err, Ok}; \
pub type Result<Value> = core::result::Result<Value, GitError>; }
type Run = dyn Fn() -> GitResult::Result<()>;

fn read() -> GitResult::Result<Vec<JobResult<(), Error>>> {
    GitResult::Err(MyGitResult::<()>::new())
}
"""


class Aliases(unittest.TestCase):
    def test_finds_the_aliases_of_result_alone(self) -> None:
        other = (
            "pub(crate) type JobResult<Value, Failure> = Result<Value, JobFailure<Failure>>;\ntype Names<T> = Vec<T>;"
        )
        self.assertEqual(aliases.alias_names([SOURCE, other]), {"GitResult", "JobResult"})

    def test_keeps_every_line_where_it_is(self) -> None:
        self.assertEqual(aliases.spell_out(SOURCE, {"GitResult"}), SPELLED_OUT)

    def test_leaves_a_longer_name_alone(self) -> None:
        self.assertEqual(aliases.spell_out("-> MyGitResult<()>", {"GitResult"}), "-> MyGitResult<()>")

    def test_changes_a_diff_as_it_changes_the_source(self) -> None:
        def diff(source: str) -> str:
            return "".join(f"+{line}" for line in source.splitlines(keepends=True))

        self.assertEqual(aliases.spell_out(diff(SOURCE), {"GitResult"}), diff(SPELLED_OUT))


if __name__ == "__main__":
    unittest.main()
