"""The commit-message checks, each returning the report it would print."""

from __future__ import annotations

import os
import string

from . import github_text, version
from .commit_message import CommitMessage
from .take import Taken, take_literal, take_while

SUBJECT_LIMIT = 72
LONG_SUBJECT_OPT_OUT = "GITGRS_ALLOW_LONG_SUBJECT"
REPOSITORY = "KSXGitHub/gitgrs"
TYPES = ("build", "chore", "ci", "docs", "feat", "fix", "perf", "refactor", "revert", "style", "test")
WRITTEN_BY_GIT = ("Merge ", 'Revert "', 'Reapply "', "fixup! ", "squash! ", "amend! ")
"""How the subjects begin that git writes itself."""


def _listed(items: list[str]) -> str:
    return "\n".join(f"    {item}" for item in items)


def bare_issue_references(message: CommitMessage) -> str | None:
    """Reject a `#NNN` that GitHub would resolve against this repository."""
    found = github_text.bare_issue_references(message.text)
    if not found:
        return None
    return f"""✖ Commit message rejected: it contains a bare "#NNN" reference.

{_listed(sorted(set(found)))}

A bare "#123" is ambiguous and a common way to mis-reference an issue:

  • Used to enumerate list items ("#1", "#2", "#3"), it instead reads as
    issue or pull request 1, 2, 3. Number the items another way, such as
    "item 1", "1.", or "(1)".

  • Used for a real issue or pull request, GitHub resolves a bare "#123"
    against THIS repository, so a number meant for another repository
    silently links to the wrong issue here.

Use an unambiguous form instead:

  • Same repo:    {REPOSITORY}#123
  • Another repo: owner/repo#123
  • Absolute URL: https://github.com/owner/repo/issues/123

Qualified ("owner/repo#123") and URL forms are always accepted, so it is
safe to qualify even same-repository references."""


def bare_mentions(message: CommitMessage) -> str | None:
    """Reject an `@handle` that GitHub would turn into a mention."""
    found = github_text.bare_mentions(message.text)
    if not found:
        return None
    return f"""✖ Commit message rejected: it contains a bare "@handle" mention.

{_listed(sorted(set(found)))}

Outside backticks, GitHub autolinks "@foo" as a user or team mention:

  • If you meant it as code (a CLI flag, a path like @scope/pkg, a version
    like pkg@1.2.3), GitHub still reads it as a mention.

  • If you meant a real account, every commit, comment, and rebase that
    carries the message pings that person again.

Wrap the handle in backticks so it renders as code and never pings:

  • `@foo`  instead of  @foo

A genuinely intended mention belongs in the pull request or issue body,
not in a commit message."""


def multiline_subject(message: CommitMessage) -> str | None:
    """Reject a first paragraph of more than one line.

    Git takes every line up to the first blank one and joins them with spaces,
    so each of them lands in the title rather than in the body.
    """
    paragraph = message.first_paragraph
    if len(paragraph) <= 1:
        return None
    joined = " ".join(line.rstrip() for line in paragraph)
    return f"""✖ Commit message rejected: the subject spans more than one line.

{_listed(list(paragraph))}

Git does not read the subject as the first line: it takes every line up to
the first blank one and joins them with spaces. So every line above lands
in the title rather than the body, and the subject reads:

    {joined}

Put a blank line after the subject so the rest becomes the body, or fold
the extra words into the subject itself. A first paragraph of more than
one line has no legitimate form, so this check has no opt-out."""


def subject_length(message: CommitMessage) -> str | None:
    """Reject a subject past the conventional 72-character cap.

    The count is of characters rather than bytes, because that is what GitHub
    truncates by and what an accented or non-Latin subject should be judged on.
    """
    opt_out = os.environ.get(LONG_SUBJECT_OPT_OUT, "")
    if opt_out not in {"true", "false", ""}:
        return f"✖ {LONG_SUBJECT_OPT_OUT} must be 'true', 'false', empty, or unset; got: {opt_out}"
    if opt_out == "true":
        return None

    subject = message.subject
    length = len(subject)
    if length <= SUBJECT_LIMIT:
        return None
    return f"""✖ Commit message rejected: the subject line is too long.

    {subject}

The subject is {length} characters; the limit is {SUBJECT_LIMIT}.

GitHub truncates a subject past {SUBJECT_LIMIT} characters in its web UI: it cuts the
line, appends an ellipsis, and folds the overflow into the body behind a
second one, so the commit reads as a mangled title and body.

Shorten the subject to {SUBJECT_LIMIT} characters or fewer (the conventional ideal is
50). Move any detail that does not fit into the commit body: a blank line
after the subject, then the rest.

If a longer subject is genuinely warranted, re-run the commit with
{LONG_SUBJECT_OPT_OUT}=true to skip this check. The other
commit-message checks still apply."""


def take_scope(text: str) -> Taken:
    """Take a scope together with its parentheses. Anything but a parenthesis may be in it."""
    opening = take_literal(text, "(")
    if opening is None:
        return None
    scope, closing, rest = opening[1].partition(")")
    if not scope.strip() or "(" in scope or not closing:
        return None
    return f"({scope})", rest


def is_conventional(subject: str) -> bool:
    """Whether the whole subject is `type: description` or `type(scope)!: description`."""
    kind = take_while(subject, string.ascii_lowercase)
    if kind is None or kind[0] not in TYPES:
        return False
    rest = kind[1]
    scope = take_scope(rest)
    if scope is not None:
        rest = scope[1]
    separator = take_literal(rest.removeprefix("!"), ": ")
    return separator is not None and bool(separator[1]) and not separator[1][0].isspace()


def conventional_subject(message: CommitMessage) -> str | None:
    """Reject a subject that is neither a Conventional Commits header nor a release."""
    subject = message.subject
    if is_conventional(subject) or version.is_version(subject) or subject.startswith(WRITTEN_BY_GIT):
        return None
    return f"""✖ Commit message rejected: the subject is no Conventional Commits header.

    {subject}

Write it as one of:

    type: what the commit does
    type(scope): what the commit does
    type(scope)!: what the commit does, and breaks

The type is one of {", ".join(TYPES)}.

The subject of a release commit is its version alone, such as 1.2.3."""


CHECKS = (bare_issue_references, bare_mentions, multiline_subject, conventional_subject, subject_length)
"""Run in this order, so that the subject is known to be one line before it is read."""
