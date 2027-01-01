"""The pieces the parsers are built from."""

from __future__ import annotations

import unittest

from lib.take import take_literal, take_run, take_while


class Take(unittest.TestCase):
    def test_take_while_is_greedy_and_declines_an_empty_prefix(self) -> None:
        self.assertEqual(take_while("112a", "12"), ("112", "a"))
        self.assertEqual(take_while("11", "12"), ("11", ""))
        self.assertIsNone(take_while("a1", "12"))

    def test_take_literal_hands_back_the_remainder(self) -> None:
        self.assertEqual(take_literal("SF:path", "SF:"), ("SF:", "path"))
        self.assertIsNone(take_literal("SF", "SF:"))

    def test_take_run_stops_at_another_character(self) -> None:
        self.assertEqual(take_run("``x`", "`"), ("``", "x`"))
        self.assertIsNone(take_run("x", "`"))
