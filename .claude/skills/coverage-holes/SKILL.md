---
name: coverage-holes
description: Run the tests under llvm-cov coverage, find the code a change adds that no test runs and the branches it adds that no test takes both ways, and settle each hole by adding the test that reaches it or deleting it as dead code. Run before pushing commits that add or edit Rust.
argument-hint: "[revision range]"
---

# Coverage holes

Code that no test runs is most often a case the tests miss or code that nothing
can reach. This skill finds those holes and settles each one.

## 1. Run the tests under coverage

```bash
just coverage
```

`just install-test-tools` installs what it needs, once. It prints one line per file and writes `target/coverage/lcov.info` and an
annotated copy of each source file under `target/coverage/text/`. Unlike the
build that ships, the instrumented one lives in `target/coverage`, so it does not
disturb the ordinary cache.

## 2. Find the holes

```bash
just coverage-holes [revision range]
```

It prints each run of lines that no test ran, among the lines the range adds.
Without a range it prints every hole in the workspace. Then read the annotated
copy around each: a line that ran can still hold a `?` that never returned early
or a condition that was always true.

## 3. Settle each hole

Find the input that would reach it. To check a guess that none does, plant a
`panic!` at the hole and run the crate's tests.

- **An input reaches it.** Add the test.
- **No input reaches it.** The code is dead, so delete it. Prefer changing the
  types so that the branch cannot be written.
- **It is a fallback that the no-panic rule forced**, such as the `None` arm of a
  `get` on an index known to be in range. First try to restructure so that the
  index is never formed. If that reads worse, keep the fallback and name it in the
  report.
- **Only the environment reaches it**: an I/O error, a window server. Keep it,
  and check that the calculation around it is a function that the tests do reach.

Run the coverage again and check that every hole is gone or named in the report.

## 4. Report

List each hole: where it is and what was done.
