"""What counts as a proof, and which crates are proved in which order."""

from __future__ import annotations

import hashlib
import io
import tarfile
import tempfile
import unittest
from pathlib import Path
from typing import Any

from lib import creusot_install, creusot_pins, creusot_verify, download
from lib.download import DownloadError, Pinned


def package(name: str, *dependencies: str, verified: bool = False) -> dict[str, Any]:
    entries = [{"name": dependency, "kind": None, "target": None} for dependency in dependencies]
    if verified:
        entries.append({"name": "creusot-std", "kind": None, "target": "cfg(creusot)"})
    return {"name": name, "dependencies": entries}


class VerifiedPackages(unittest.TestCase):
    def test_a_crate_comes_after_the_verified_crates_it_reaches(self) -> None:
        metadata = {
            "packages": [
                package("a", "middle", verified=True),
                package("middle", "z"),
                package("z", verified=True),
                package("plain"),
            ]
        }
        self.assertEqual(creusot_verify.verified_packages(metadata), ["z", "a"])

    def test_the_same_dependency_outside_cfg_creusot_verifies_nothing(self) -> None:
        self.assertEqual(creusot_verify.verified_packages({"packages": [package("a", "creusot-std")]}), [])


class Outcome(unittest.TestCase):
    def test_reads_the_count_from_the_closing_line(self) -> None:
        self.assertEqual(creusot_verify.proved_files("noise\nProved (12 files)\n"), 12)
        self.assertEqual(creusot_verify.proved_files("Proved (1 file)"), 1)
        for text in ("", "Proved", "Proved (files)", "Proved (x files)", "Not Proved (3 files)"):
            with self.subTest(text):
                self.assertEqual(creusot_verify.proved_files(text), 0)

    def test_tells_a_crate_warning_from_a_manifest_warning(self) -> None:
        self.assertTrue(creusot_verify.warned("warning: `a` (lib) generated 2 warnings"))
        self.assertFalse(creusot_verify.warned("warning: `a` (manifest) generated 1 warning"))
        self.assertFalse(creusot_verify.warned("warning: unused"))

    def test_tells_a_prover_that_was_not_timed_from_a_proof_that_failed(self) -> None:
        text = "Error: can not calibrate prover cvc5@ (N=47, Timeout (5.0s))\nError: 'why3find prove' failed\n"
        self.assertTrue(creusot_verify.remembers_a_busy_machine(text))
        self.assertFalse(creusot_verify.remembers_a_busy_machine("Error: 'why3find prove' failed\n"))

    def test_forgetting_the_provers_leaves_the_rest(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / ".why3find" / "z3@").mkdir(parents=True)
            (root / "verif").mkdir()
            creusot_verify.forget_provers(root)
            creusot_verify.forget_provers(root)
            self.assertEqual([path.name for path in root.iterdir()], ["verif"])

    def test_a_run_has_to_prove_every_file_it_generated(self) -> None:
        self.assertEqual(creusot_verify.problems("a", generated=3, proved=3, had_warnings=False), [])
        for generated, proved, had_warnings in ((3, 2, False), (0, 0, False), (3, 3, True)):
            with self.subTest((generated, proved, had_warnings)):
                found = creusot_verify.problems("a", generated=generated, proved=proved, had_warnings=had_warnings)
                self.assertEqual(len(found), 1)

    def test_counts_the_files_of_the_crate_alone(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            for path in ("verif/a_b_rlib/M.coma", "verif/a_b_rlib/deep/N.coma", "verif/other_rlib/O.coma"):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).touch()
            self.assertEqual(creusot_verify.generated_files(root, "a-b"), 2)
            self.assertEqual(creusot_verify.generated_files(root, "missing"), 0)


class Install(unittest.TestCase):
    def test_the_data_home_follows_the_rules_of_cargo_creusot(self) -> None:
        home = Path("/home/a")
        self.assertEqual(creusot_install.data_home({}, home), home / ".local/share/creusot")
        self.assertEqual(creusot_install.data_home({"XDG_DATA_HOME": "/data"}, home), Path("/data/creusot"))
        environment = {"XDG_DATA_HOME": "/data", "CREUSOT_DATA_HOME": "/creusot"}
        self.assertEqual(creusot_install.data_home(environment, home), Path("/creusot"))

    def test_an_archive_cannot_write_outside_its_prefix(self) -> None:
        archive = io.BytesIO()
        with tarfile.open(fileobj=archive, mode="w") as opened:
            opened.addfile(tarfile.TarInfo("../outside"))
        with tempfile.TemporaryDirectory() as scratch, self.assertRaises(tarfile.FilterError):
            creusot_install.unpack(archive.getvalue(), Path(scratch) / "prefix")

    def test_a_solver_missing_from_its_archive_is_reported(self) -> None:
        empty_zip = b"PK\x05\x06" + bytes(18)
        solver = creusot_pins.Solver("z3", Pinned("https://example.com/z3.zip", ""), "bin/z3")
        with self.assertRaises(DownloadError):
            creusot_install.solver_program(solver, empty_zip)


class Kept(unittest.TestCase):
    def test_a_kept_download_is_used_only_while_it_matches_its_pin(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            directory = Path(scratch)
            pinned = Pinned("https://example.com/dir/file", hashlib.sha256(b"good").hexdigest())
            self.assertIsNone(download.kept(directory, pinned))
            (directory / "file").write_bytes(b"bad")
            self.assertIsNone(download.kept(directory, pinned))
            (directory / "file").write_bytes(b"good")
            self.assertEqual(download.kept(directory, pinned), b"good")
            self.assertIsNone(download.kept(None, pinned))
