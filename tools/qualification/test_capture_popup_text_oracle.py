"""Check the popup probe against independent pinned captures, without Chrome."""

import json
import sys
import unittest
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_popup_text_oracle as probe  # noqa: E402
import compare_popup_text as comparison  # noqa: E402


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

    def test_component_details_keep_outside_ink_and_reject_stale_measurements(self):
        directory = probe.ROOT / "tests/fidelity/fixtures/opacity-lcd-text-v1"
        reference = directory / "on-page-1.png"
        old = directory / "filter-elsewhere-1.png"
        item = {"before": probe.harness.compare_images(reference, old),
                "after": probe.harness.compare_images(reference, reference)}
        sample = {"rgba_sha256": item["before"]["chromium_rgba_sha256"],
                  "lines": [{"text": "line", "ink": 1, "smoothing": "lcd",
                             "device_rect": [0, 0, 240, 40]}]}
        comparison.popup_details(item, reference, old, reference, sample)
        self.assertGreater(item["changed_outside_text_pixels"], 0)
        self.assertGreater(item["lines"][0]["before"], 0)
        self.assertEqual(item["lines"][0]["after"], 0)
        self.assertEqual(item["after"]["outside_text_pixels"], 0)
        self.assertEqual(item["before"]["mismatched_pixels"],
                         item["lines"][0]["before"] + item["changed_outside_text_pixels"])
        sample["rgba_sha256"] = "stale"
        with self.assertRaises(ValueError):
            comparison.popup_details(item, reference, old, reference, sample)

    def test_pages_are_distinct_and_include_a_control(self):
        rows = [*probe.cases(), *probe.cases(coverage=True)]
        self.assertEqual(len({r["name"] for r in rows}), len(rows))
        for case in rows:
            self.assertEqual(probe.document(case).count(probe.TEXT), 2, case)

    def test_two_neutral_fills_remove_the_background(self):
        dark = Image.new("RGBA", (1, 1), (10, 20, 30, 255))
        light = Image.new("RGBA", (1, 1), (110, 120, 130, 255))
        def mode():
            return probe.smoothing(dark, light, [0, 0, 1, 1], 1, paired=True)["smoothing"]
        self.assertEqual(mode(), "grey")
        light.putpixel((0, 0), (110, 121, 130, 255))
        self.assertEqual(mode(), "lcd")

    def test_fixture_describes_every_page_and_both_animation_phases(self):
        self.check_pages("chromium-linux.json", probe.cases())

    def test_fixture_describes_all_coverage_probes(self):
        self.check_pages("coverage-linux.json", probe.cases(coverage=True))

    def check_pages(self, name, cases):
        path = probe.ROOT / "tests/fidelity/fixtures/popup-text-v1" / name
        data = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(data["css"], probe.CSS)
        self.assertEqual(data["geist_sha256"], probe.harness.sha256_file(probe.FONT))
        self.assertEqual(data["viewport"], list(probe.VIEWPORT))
        for row, case in zip(data["cases"], cases, strict=True):
            samples = row.pop("samples")
            self.assertEqual(row, case)
            self.assertEqual(set(samples), {"1", "1.25", "1.5", "2"})
            for phases in samples.values():
                self.assertEqual(set(phases), {"running", "ended"} if case["animation"] else {"static"})
                for frame in phases.values():
                    lines = [data["lines"][i] for i in data["frames"][frame]["lines"]]
                    self.assertCountEqual([line["role"] for line in lines], ["control", "subject"])
                    self.assertTrue(all(line["ink"] and line["text"] == probe.TEXT for line in lines))


if __name__ == "__main__":
    unittest.main()
