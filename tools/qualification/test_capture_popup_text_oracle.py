"""Check the popup probe against independent pinned captures, without Chrome."""

import sys
import unittest
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_popup_text_oracle as probe  # noqa: E402


class PopupTextTests(unittest.TestCase):
    def test_neutral_glyphs_in_chrome_opacity_fixtures(self):
        directory = probe.ROOT / "tests/fidelity/fixtures/opacity-lcd-text-v1"
        for name, expected in [("no-group", "lcd"), ("on-page", "lcd"), ("filter-elsewhere", "grey")]:
            for scale in (1, 1.25, 1.5, 2):
                path = directory / f"{name}-{scale}.png"
                frame = probe.pictures.pixels(path.read_bytes())
                white = Image.new("RGBA", frame.size, "white")
                # Only the first 40 CSS pixels hold text. The green box on
                # the filter page is below this line.
                measured = probe.smoothing(frame, white, [0, 0, 240, 40], scale)
                self.assertEqual(measured["smoothing"], expected, path.name)

    def test_only_changed_pixels_inside_the_line_count(self):
        empty = Image.new("RGBA", (10, 10), "white")
        empty.putpixel((3, 3), (0, 128, 0, 255))
        frame = empty.copy()
        frame.putpixel((6, 4), (20, 21, 20, 255))
        rect = [2, 2, 4, 4]
        self.assertEqual(probe.smoothing(frame, empty, rect, 1.5)["smoothing"], "no-ink")
        frame.putpixel((5, 4), (20, 20, 20, 255))
        self.assertEqual(probe.smoothing(frame, empty, rect, 1.5)["smoothing"], "grey")
        frame.putpixel((5, 4), (20, 21, 20, 255))
        self.assertEqual(probe.smoothing(frame, empty, rect, 1.5)["smoothing"], "lcd")

    def test_pages_are_distinct_and_include_a_control(self):
        rows = list(probe.cases())
        self.assertEqual(len({r["name"] for r in rows}), len(rows))
        for case in rows:
            self.assertEqual(probe.document(case).count(probe.TEXT), 2, case)


if __name__ == "__main__":
    unittest.main()
