"""Tests for the picture scores of compare.py: `python -I -X utf8 tools/test_compare.py`.
They need numpy and Pillow and are skipped without them."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

try:
    import numpy
except ImportError:
    numpy = None

import compare  # noqa: E402


def page(height=100, width=100, colour=255):
    return numpy.full((height, width, 3), colour, dtype=numpy.int16)


@unittest.skipIf(numpy is None, "numpy is not installed")
class InkScore(unittest.TestCase):
    def test_white_area_hides_a_miss_from_pixel_but_not_from_ink(self):
        want, got = page(), page()
        got[10:50, 10:50] = 0
        self.assertAlmostEqual(compare.pixel_score(want, got), 0.84, places=3)
        self.assertEqual(compare.ink_score(want, got), 0.0)

    def test_identical_pictures(self):
        want = page()
        want[10:20, 10:20] = 0
        self.assertEqual(compare.ink_score(want, want.copy()), 1.0)

    def test_a_shifted_block_matches_where_the_blocks_overlap(self):
        want, got = page(), page()
        want[0:10, 0:10] = 0
        got[0:10, 5:15] = 0
        # 100 ink pixels each, 50 shared, 150 in either picture; 100 of
        # the 10000 pixels differ.
        self.assertAlmostEqual(compare.ink_score(want, got), 50 / 150, places=3)
        self.assertEqual(compare.pixel_score(want, got), 0.99)

    def test_no_ink_anywhere_is_a_match(self):
        self.assertEqual(compare.ink_score(page(), page()), 1.0)

    def test_a_coloured_page_background_is_not_ink(self):
        want, got = page(colour=200), page(colour=200)
        want[10:20, 10:20] = 0
        got[10:20, 10:20] = 0
        self.assertEqual(compare.ink_score(want, got), 1.0)

    def test_a_shorter_render_loses_the_ink_it_does_not_reach(self):
        want = page(height=100)
        want[60:70, 0:10] = 0
        self.assertEqual(compare.ink_score(want, page(height=50)), 0.0)

    def test_near_colours_match_within_the_threshold(self):
        want, got = page(), page()
        want[0:10, 0:10] = 0
        got[0:10, 0:10] = compare.PIXEL_THRESHOLD
        self.assertEqual(compare.ink_score(want, got), 1.0)


if __name__ == "__main__":
    unittest.main()
