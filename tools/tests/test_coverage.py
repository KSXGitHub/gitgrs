"""Which unrun lines a change is answerable for."""

from __future__ import annotations

import unittest
from pathlib import Path

from lib import coverage

REPORT = """SF:/work/lib/a.rs
DA:1,0
DA:2,0
DA:3,5
DA:7,0
end_of_record
SF:/work/lib/b.rs
DA:1,10
end_of_record
"""

DIFF = """diff --git lib/a.rs lib/a.rs
--- lib/a.rs
+++ lib/a.rs
@@ -1,0 +2,2 @@ fn a() {
+x
+y
@@ -9 +7 @@
-old
+new
@@ -12,3 +9,0 @@
-gone
"""


class Coverage(unittest.TestCase):
    def test_reads_the_lines_with_no_hit(self) -> None:
        self.assertEqual(coverage.unrun_lines(REPORT), {"/work/lib/a.rs": {1, 2, 7}, "/work/lib/b.rs": set()})

    def test_reads_the_lines_a_diff_adds(self) -> None:
        self.assertEqual(coverage.added_lines(DIFF), {"lib/a.rs": {2, 3, 7}})

    def test_joins_consecutive_lines(self) -> None:
        self.assertEqual(coverage.runs({5, 1, 2, 3}), [(1, 3), (5, 5)])

    def test_names_every_hole_without_a_range(self) -> None:
        unrun = coverage.unrun_lines(REPORT)
        self.assertEqual(coverage.holes(unrun, Path("/work"), None), ["lib/a.rs:1-2", "lib/a.rs:7"])

    def test_names_only_the_holes_that_the_range_adds(self) -> None:
        unrun = coverage.unrun_lines(REPORT)
        added = coverage.added_lines(DIFF)
        self.assertEqual(coverage.holes(unrun, Path("/work"), added), ["lib/a.rs:2", "lib/a.rs:7"])
