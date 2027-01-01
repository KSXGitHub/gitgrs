"""The contract a release commit holds to, checked locally and again in CI.

A release is cut by tagging a commit `X.Y.Z` or `X.Y.Z-suffix`. Four things have
to agree: the tag, the whole commit message, the workspace version in
`Cargo.toml`, and the version of every workspace member in `Cargo.lock`. The
commit changes nothing but these versions.
"""

from __future__ import annotations

from collections.abc import Iterable, Iterator
from pathlib import Path

from . import commit_message, version
from .commit_checks import WRITTEN_BY_GIT
from .commit_message import CommitMessage
from .console import say
from .gitcmd import GitError, git_output
from .version import VersionError

RELEASE_FILES = (version.MANIFEST, version.LOCKFILE)
PREPARED = "prepared"


def message_problems(message: CommitMessage, tag: str) -> list[str]:
    """Why this commit message does not announce `tag`, or nothing if it does."""
    problems: list[str] = []
    if message.subject != tag:
        problems.append(f"the subject is {message.subject!r}, but the tag is {tag!r}")
    if message.body:
        problems.append(f"the message has a body, which a release commit may not: {message.body[0]!r}")
    return problems


def files_problems(manifest: str, lockfile: str, tag: str) -> list[str]:
    """Why the contents of these two files do not state `tag`."""
    try:
        stated = version.manifest_version(manifest)
        locked = version.lockfile_versions(lockfile)
    except VersionError as error:
        return [str(error)]
    problems: list[str] = []
    if stated != tag:
        problems.append(f"{version.MANIFEST} states {stated!r}, but the tag is {tag!r}")
    problems += [
        f"{version.LOCKFILE} locks {name} at {found!r}, but the tag is {tag!r}"
        for name, found in sorted(locked.items())
        if found != tag
    ]
    return problems


def version_problems(old: list[str], new: list[str], tag: str) -> list[str]:
    """Where a release commit changes more of the two files than their version."""
    try:
        is_manifest_kept = version.with_version(old[0], tag) == new[0]
        is_lockfile_kept = version.without_member_versions(old[1]) == version.without_member_versions(new[1])
    except VersionError as error:
        return [str(error)]
    kept = {version.MANIFEST: is_manifest_kept, version.LOCKFILE: is_lockfile_kept}
    return [f"{name} changes more than the version" for name, is_kept in kept.items() if not is_kept]


def report(tag: str, problems: list[str]) -> int:
    if not problems:
        say(f"release-contract: {tag} holds")
        return 0
    say(f"✖ The release contract does not hold for {tag}:")
    for problem in problems:
        say(f"    • {problem}")
    say(
        "\nA commit tagged X.Y.Z or X.Y.Z-suffix must carry that version as its whole\n"
        f"message, and {version.MANIFEST} and {version.LOCKFILE} at that commit must state it too."
    )
    return 1


def _contents(repo: Path, revision: str) -> tuple[list[str], list[str]]:
    """The release files at a revision, or why one of them cannot be read."""
    contents: list[str] = []
    for name in RELEASE_FILES:
        try:
            contents.append(git_output(["show", f"{revision}:{name}"], cwd=repo))
        except GitError:
            return [], [f"{name} does not exist at {revision or 'the index'}"]
    return contents, []


def check_commit(tag: str, commit: str, repo: Path) -> list[str]:
    """Check a commit that already exists, by its message and its files."""
    stored = commit_message.from_stored(git_output(["log", "-1", "--format=%B", commit], cwd=repo))
    return message_problems(stored, tag) + _change_problems(repo, tag, f"{commit}^", commit)


def check_tag(repo: Path, ref: str, commit: str) -> int:
    """Check a tag against the commit it points at. Used by CI and by `just`."""
    tag = version.strip_ref_prefix(ref)
    if not version.is_version(tag):
        return report(tag, [f"a release tag is X.Y.Z or X.Y.Z-suffix; got {tag!r}"])
    return report(tag, check_commit(tag, commit, repo))


def staged_problems(repo: Path, tag: str) -> list[str]:
    """What the index holds that a release of `tag` may not.

    `git commit --amend` replaces the commit that this compares with, which no hook of a
    commit can tell. `check_commit` sees what such a commit changes once it has a tag.
    """
    return _change_problems(repo, tag, "HEAD", "")


def _change_problems(repo: Path, tag: str, before: str, after: str) -> list[str]:
    """What the step from one revision to another has that a release may not. The index is `""`."""
    new, missing = _contents(repo, after)
    if missing:
        return missing
    problems = files_problems(new[0], new[1], tag)
    old, _ = _contents(repo, before)
    if not old:
        return problems
    if not problems:
        problems = version_problems(old, new, tag)
    revisions = [before, after] if after else ["--cached", before]
    changed = git_output(["diff", "--name-only", "-z", *revisions], cwd=repo).split("\0")
    others = sorted({name for name in changed if name} - set(RELEASE_FILES))
    return problems + [f"{name} changes as well, which belongs in a commit before the release" for name in others]


def check_staged_version(repo: Path) -> int:
    """Refuse a new version in a commit that does not announce it."""
    old, _ = _contents(repo, "HEAD")
    new, _ = _contents(repo, "")
    if not old or not new:
        return 0
    try:
        before, after = version.manifest_version(old[0]), version.manifest_version(new[0])
    except VersionError:
        return 0
    if before == after:
        return 0
    say(
        f"✖ {version.MANIFEST} changes the version from {before} to {after}.\n\n"
        f"Only a release commit does that, and its whole message is {after}."
    )
    return 1


def check_staged_message(repo: Path, message: CommitMessage) -> int:
    """Judge the message a commit is about to be written with.

    Only a subject that reads as a version claims to be a release.
    """
    subject = message.subject
    if version.is_version(subject):
        return report(subject, message_problems(message, subject) + staged_problems(repo, subject))
    return 0 if subject.startswith(WRITTEN_BY_GIT) else check_staged_version(repo)


def check_refs(repo: Path, updates: Iterable[tuple[str, str]]) -> int:
    """Judge every release-shaped tag among these `(ref, new sha)` pairs.

    A ref that is not a tag, a tag whose name is not a version, and a deletion,
    whose new sha is all zeroes, each have nothing to verify.
    """
    status = 0
    for ref, new_sha in updates:
        if not ref.startswith(version.TAG_PREFIX):
            continue
        tag = version.strip_ref_prefix(ref)
        if not version.is_version(tag) or set(new_sha) == {"0"}:
            continue
        status |= report(tag, check_commit(tag, new_sha, repo))
    return status


def pushed_updates(lines: Iterable[str]) -> Iterator[tuple[str, str]]:
    """What `pre-push` is fed: `<local-ref> <local-sha> <remote-ref> <remote-sha>`.

    The remote ref is the one a push writes: `git push origin HEAD:refs/tags/1.2.3`
    makes a tag without a local one.
    """
    for line in lines:
        fields = line.split()
        if len(fields) >= 3:
            yield fields[2], fields[1]


def transaction_updates(lines: Iterable[str]) -> Iterator[tuple[str, str]]:
    """What `reference-transaction` is fed: `<old-value> <new-value> <ref>`."""
    for line in lines:
        fields = line.split()
        if len(fields) >= 3:
            yield fields[2], fields[1]


def check_pushed_refs(repo: Path, lines: Iterable[str]) -> int:
    """Judge every release-shaped tag a push would send."""
    return check_refs(repo, pushed_updates(lines))


def check_created_refs(repo: Path, state: str, lines: Iterable[str]) -> int:
    """Judge every release-shaped tag a ref transaction is about to write.

    Only a non-zero exit from `prepared` stops the update. A tag arriving from a
    fetch reaches this hook the same way as one `git tag` writes, which is why
    the report names the way to take it anyway.
    """
    if state != PREPARED:
        return 0
    status = check_refs(repo, transaction_updates(lines))
    if status != 0:
        say(
            "\nIf this tag is arriving from a fetch rather than one you are writing,\n"
            "`git -c core.hooksPath= fetch` takes it without this check."
        )
    return status
