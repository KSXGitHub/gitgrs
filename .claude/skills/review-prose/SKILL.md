---
name: review-prose
description: Review the prose a change adds or edits (doc comments, comments, markdown, test names, the text the window shows) against the writing conventions in CLAUDE.md, and fix every violation. Run before every commit over the staged diff, and by hand over a range of commits.
argument-hint: "[revision range]"
---

# Review prose

The conventions live under "Writing" in [`CLAUDE.md`](../../../CLAUDE.md). Read
them there each time rather than from memory.

## 1. Settle the diff

- Given a revision range, review `git diff <range>`.
- Before a commit, review `git diff --cached`.
- Otherwise, review `git diff origin/master`.

## 2. Collect the passages

Every passage the diff adds or edits is under review. Among the kinds:

- doc comments and comments in Rust, Python, shell, TOML, YAML and the `justfile`;
- markdown, skills included;
- test names;
- the text the program shows: labels, tooltips, errors, `--help`.

Read each passage whole, and its untouched neighbours too, since an insertion can
turn an unchanged "the function below" into a reference to the wrong one.

## 3. Check every passage against every convention

Take the conventions one at a time and check every passage against each.
Reading a passage once against all of them checks it only against the few that
come to mind.

Ask of each comment first whether it should exist. If a better name would say the
same thing, rename and delete the comment.

Text the program shows has one rule more: say what happened and what the user can
do about it, in words that appear in the window.

## 4. Fix and report

Rewrite each violation, then read the rewrite against the conventions again. List
each violation: where it was, which convention it broke, how it was fixed. If
there was none, say so.
