---
name: mutation-test
description: Check that every test a change adds or edits fails when what it pins is broken, by making temporary mutations and running it. Fix a test that survives a mutation it should catch, and delete a vacuous one. Run before pushing commits that add or edit tests.
argument-hint: "[revision range]"
---

# Mutation test

A test is worth keeping when it fails once the behaviour it claims to pin breaks,
and passes while that behaviour holds.

## 1. Start from a clean tree

Commit first. A mutation is undone with `git restore`, which also discards
whatever was not committed.

## 2. Let the tool find the survivors

```bash
just mutants <revision range>
```

`just install-test-tools` installs what it needs, once. It runs `cargo mutants` over the lines the range changes, in a copy of the tree,
and lists the mutants that no test caught in `mutants.out/missed.txt`. Without a
range it mutates the whole workspace, which takes hours.

For the Python in `tools/`, mutate by hand as below.

## 3. Mutate by hand what the tool cannot

`cargo mutants` replaces a function body and swaps an operator. It does not know
what a test claims. For each test the change adds or edits, write down the
behaviour it pins, then make the smallest edit that breaks that behaviour:

- **Break the code.** Delete the guard, invert the condition, move the threshold
  by one.
- **Break the input.** Give the test the nearest input that should behave the
  other way.
- **Break the expectation.** Change the expected value. A test that still passes
  compares nothing.

Predict the failure, run the one test, and compare. A failure for another reason
means that either the mutation missed or the test pins something else. Undo each
mutation with `git restore <path>` before the next.

## 4. Act on each result

- **Fails as predicted.** Leave it.
- **Passes.** Add the case that reaches the code, or assert the value rather than
  its presence. Repeat the mutation.
- **Passes under every mutation of its claim.** The test is vacuous: it asserts
  something true by construction. Delete it.
- **Fails only where another test with the same claim fails.** One of the two is
  redundant. Delete it.
- **The mutant behaves the same.** Some mutations change nothing observable, such
  as a capacity or a cache. Name it in the report. If the code makes no
  difference, ask whether it should exist.

## 5. Report

One row per test or mutant: the claim, the mutation, the result, what was done.
