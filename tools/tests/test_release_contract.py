"""Whether a tag, the commit message it points at, and the stated versions agree."""

from __future__ import annotations

import io
import os
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path

from lib import layout, release_contract, version
from lib.commit_message import from_stored

ZERO_SHA = "0" * 40
TAG_WRITE = [f"{ZERO_SHA} ccc333 refs/tags/1.2.3"]


def manifest(stated: str) -> str:
    return f'[workspace.package]\nversion = "{stated}"\n'


def lockfile(locked: str) -> str:
    return f'[[package]]\nname = "gitgrs"\nversion = "{locked}"\n'


class MessageProblems(unittest.TestCase):
    def test_a_message_of_the_tag_alone_holds(self) -> None:
        self.assertEqual(release_contract.message_problems(from_stored("1.2.3\n\n\n"), "1.2.3"), [])

    def test_reports_a_subject_that_is_not_the_tag(self) -> None:
        (problem,) = release_contract.message_problems(from_stored("1.2.4\n"), "1.2.3")
        self.assertIn("1.2.4", problem)
        self.assertIn("1.2.3", problem)

    def test_reports_a_body(self) -> None:
        (problem,) = release_contract.message_problems(from_stored("1.2.3\n\nfirst release\n"), "1.2.3")
        self.assertIn("first release", problem)


class FilesProblems(unittest.TestCase):
    def test_files_that_state_the_tag_hold(self) -> None:
        self.assertEqual(release_contract.files_problems(manifest("1.2.3"), lockfile("1.2.3"), "1.2.3"), [])

    def test_reports_each_file_that_states_another(self) -> None:
        (problem,) = release_contract.files_problems(manifest("1.2.4"), lockfile("1.2.3"), "1.2.3")
        self.assertIn(version.MANIFEST, problem)
        (problem,) = release_contract.files_problems(manifest("1.2.3"), lockfile("1.2.4"), "1.2.3")
        self.assertIn(version.LOCKFILE, problem)

    def test_reports_a_file_that_states_none(self) -> None:
        self.assertEqual(len(release_contract.files_problems("", lockfile("1.2.3"), "1.2.3")), 1)


class Updates(unittest.TestCase):
    """The two line formats put the new sha in different places."""

    def test_a_push_line_names_the_sha_then_the_ref_it_makes(self) -> None:
        line = "HEAD aaa111 refs/tags/1.2.3 bbb222"
        self.assertEqual(list(release_contract.pushed_updates([line, "", "x"])), [("refs/tags/1.2.3", "aaa111")])

    def test_a_transaction_line_names_the_values_then_the_ref(self) -> None:
        line = f"{ZERO_SHA} ccc333 refs/tags/1.2.3"
        self.assertEqual(list(release_contract.transaction_updates([line, "", "x y"])), [("refs/tags/1.2.3", "ccc333")])


class HookFilter(unittest.TestCase):
    def test_the_hook_looks_for_the_prefix_check_refs_reads(self) -> None:
        hook = (layout.repository_root() / ".githooks" / "reference-transaction").read_text(encoding="utf-8")
        code = [line for line in hook.splitlines() if not line.lstrip().startswith("#")]
        self.assertIn(version.TAG_PREFIX, "\n".join(code))


class Repository(unittest.TestCase):
    """The contract against a repository that holds one release commit."""

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo = Path(scratch.name)
        self.git("init", "--quiet")
        self.write("1.2.3", "1.2.3")
        self.git("commit", "--quiet", "--message", "1.2.3")
        self.commit = self.git("rev-parse", "HEAD").strip()

    def git(self, *arguments: str) -> str:
        environment = {
            "PATH": os.environ["PATH"],
            "HOME": str(self.repo),
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "a",
            "GIT_AUTHOR_EMAIL": "a@example.com",
            "GIT_COMMITTER_NAME": "a",
            "GIT_COMMITTER_EMAIL": "a@example.com",
        }
        command = ["git", "-C", str(self.repo), *arguments]
        return subprocess.run(command, env=environment, capture_output=True, text=True, check=True).stdout

    def write(self, stated: str, locked: str) -> None:
        (self.repo / version.MANIFEST).write_text(manifest(stated), encoding="utf-8")
        (self.repo / version.LOCKFILE).write_text(lockfile(locked), encoding="utf-8")
        self.git("add", version.MANIFEST, version.LOCKFILE)

    def test_a_release_commit_holds_for_its_own_tag_alone(self) -> None:
        with redirect_stderr(io.StringIO()) as narration:
            self.assertEqual(release_contract.check_tag(self.repo, "refs/tags/1.2.3", self.commit), 0)
            self.assertEqual(release_contract.check_tag(self.repo, "refs/tags/1.2.4", self.commit), 1)
            self.assertEqual(release_contract.check_tag(self.repo, "refs/tags/v1.2.3", self.commit), 1)
        self.assertIn("1.2.4", narration.getvalue())

    def test_a_commit_without_the_files_is_reported(self) -> None:
        self.git("rm", "--quiet", version.LOCKFILE)
        self.git("commit", "--quiet", "--message", "1.2.3")
        with redirect_stderr(io.StringIO()) as narration:
            self.assertEqual(release_contract.check_tag(self.repo, "1.2.3", "HEAD"), 1)
        self.assertIn(version.LOCKFILE, narration.getvalue())

    def test_a_staged_release_has_to_state_its_version(self) -> None:
        self.write("1.2.4", "1.2.4")
        with redirect_stderr(io.StringIO()):
            self.assertEqual(release_contract.check_staged_message(self.repo, from_stored("1.2.4\n")), 0)
            self.assertEqual(release_contract.check_staged_message(self.repo, from_stored("1.2.5\n")), 1)

    def check_staged(self, message: str) -> tuple[int, str]:
        with redirect_stderr(io.StringIO()) as narration:
            status = release_contract.check_staged_message(self.repo, from_stored(message))
        return status, narration.getvalue()

    def stage(self, name: str, text: str) -> None:
        (self.repo / name).write_text(text, encoding="utf-8")
        self.git("add", name)

    def test_only_a_release_changes_the_version(self) -> None:
        self.write("1.2.4", "1.2.4")
        status, narration = self.check_staged("chore: a new version\n")
        self.assertEqual(status, 1)
        self.assertIn("from 1.2.3 to 1.2.4", narration)
        self.assertEqual(self.check_staged('Revert "1.2.3"\n')[0], 0)

    def test_an_ordinary_commit_keeps_the_version(self) -> None:
        self.stage(version.MANIFEST, manifest("1.2.3") + "[workspace.lints]\n")
        self.stage("other", "")
        self.assertEqual(self.check_staged("fix: a thing\n"), (0, ""))

    def test_a_release_changes_nothing_else(self) -> None:
        self.write("1.2.4", "1.2.4")
        self.stage("other", "")
        status, narration = self.check_staged("1.2.4\n")
        self.assertEqual(status, 1)
        self.assertIn("other changes as well", narration)
        self.git("rm", "--quiet", "--cached", "other")
        for name, text in (
            (version.MANIFEST, manifest("1.2.4") + "[workspace.lints]\n"),
            (version.LOCKFILE, lockfile("1.2.4") + lockfile("9.9.9").replace("gitgrs", "new") + 'source = "a"\n'),
        ):
            with self.subTest(name):
                self.write("1.2.4", "1.2.4")
                self.stage(name, text)
                status, narration = self.check_staged("1.2.4\n")
                self.assertEqual(status, 1)
                self.assertIn(f"{name} changes more", narration)

    def test_a_tagged_release_changed_nothing_else_either(self) -> None:
        self.write("1.2.4", "1.2.4")
        self.git("commit", "--quiet", "--message", "1.2.4")
        with redirect_stderr(io.StringIO()):
            self.assertEqual(release_contract.check_tag(self.repo, "1.2.4", "HEAD"), 0)
        self.stage("other", "")
        self.git("commit", "--quiet", "--amend", "--no-edit")
        with redirect_stderr(io.StringIO()) as narration:
            self.assertEqual(release_contract.check_tag(self.repo, "1.2.4", "HEAD"), 1)
        self.assertIn("other changes as well", narration.getvalue())

    def test_the_version_that_is_already_stated_can_be_released(self) -> None:
        self.assertEqual(self.check_staged("1.2.3\n")[0], 0)

    def test_a_pushed_tag_is_checked_against_its_commit(self) -> None:
        good = f"refs/tags/1.2.3 {self.commit} refs/tags/1.2.3 {ZERO_SHA}"
        bad = f"HEAD {self.commit} refs/tags/1.2.4 {ZERO_SHA}"
        with redirect_stderr(io.StringIO()):
            self.assertEqual(release_contract.check_pushed_refs(self.repo, [good]), 0)
            self.assertEqual(release_contract.check_pushed_refs(self.repo, [good, bad]), 1)

    def test_a_ref_with_nothing_to_verify_is_passed_over(self) -> None:
        lines = [
            f"{ZERO_SHA} {self.commit} refs/heads/1.2.4",
            f"{ZERO_SHA} {self.commit} refs/tags/nightly",
            f"{self.commit} {ZERO_SHA} refs/tags/1.2.4",
        ]
        self.assertEqual(release_contract.check_created_refs(self.repo, "prepared", lines), 0)

    def test_a_written_tag_is_checked_while_it_can_still_be_stopped(self) -> None:
        lines = [f"{ZERO_SHA} {self.commit} refs/tags/1.2.4"]
        with redirect_stderr(io.StringIO()):
            self.assertEqual(release_contract.check_created_refs(self.repo, "prepared", lines), 1)
        for state in ("committed", "aborted"):
            self.assertEqual(release_contract.check_created_refs(self.repo, state, TAG_WRITE), 0)
