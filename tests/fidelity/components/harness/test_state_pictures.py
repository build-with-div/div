"""Unit tests for the state pictures harness; no Chromium needed."""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reference_harness as harness  # noqa: E402
import state_pictures as states  # noqa: E402


class StatesFileTests(unittest.TestCase):
    def setUp(self) -> None:
        self.pictures = states.load_states()["pictures"]

    def test_every_picture_has_a_page_and_known_steps(self) -> None:
        ids = [picture["id"] for picture in self.pictures]
        self.assertEqual(len(ids), len(set(ids)))
        for picture in self.pictures:
            self.assertIn(picture["state"], states.STATE_CHECKS)
            self.assertIn(picture["page"], ("static", "live", "popup"))
            self.assertTrue(picture["steps"])
            for step in picture["steps"]:
                self.assertEqual(len(set(step) - {"shift"}), 1, step)
                self.assertIn(next(iter(step)), ("hover", "down", "click", "press", "focus"))
            for theme in states.THEMES:
                page = states.page_file(picture, theme, harness.POPUP_PAGES / "pages")
                self.assertTrue(page.is_file(), page)

    def test_the_ten_components_have_the_states_their_classes_style(self) -> None:
        seen: dict[str, set[str]] = {}
        for picture in self.pictures:
            seen.setdefault(picture["component"], set()).add(picture["state"])
        full = {"hover", "focus-visible", "pressed", "disabled"}
        for component in ("button", "input", "checkbox", "switch", "tabs"):
            self.assertEqual(seen.pop(component), full, component)
        self.assertEqual(seen.pop("dialog"), full - {"disabled"})
        # Not focusable: the pointer must change nothing.
        for component in ("badge", "card", "label", "separator"):
            self.assertIn("hover", seen.pop(component))
        self.assertEqual(seen, {})


class PictureTests(unittest.TestCase):
    def picture(self, *rectangles) -> Image.Image:
        image = Image.new("RGBA", (40, 20), (255, 255, 255, 255))
        for box, color in rectangles:
            ImageDraw.Draw(image).rectangle(box, fill=color)
        return image

    def test_a_difference_is_outside_text_unless_a_text_box_covers_it(self) -> None:
        plain = self.picture()
        marked = self.picture(((4, 4, 7, 7), "black"), ((20, 4, 20, 4), "black"))
        mask = states.difference_mask(plain, marked)
        self.assertEqual(states.outside_text(mask, [], 1), 17)
        self.assertEqual(states.outside_text(mask, [[4, 4, 8, 8]], 1), 1)
        # In device pixels a box covers every pixel it touches, no more.
        self.assertEqual(states.outside_text(mask, [[2, 2, 4, 4]], 2), 1)
        self.assertEqual(states.outside_text(mask, [[2.1, 2, 3.4, 4]], 2), 5)
        self.assertEqual(states.outside_text(mask, [[0, 0, 40, 20]], 1), 0)

    def test_the_picture_with_the_caret_is_chosen(self) -> None:
        hidden = self.picture()
        shown = self.picture(((10, 2, 10, 16), "black"))
        self.assertIs(states.with_caret(hidden, shown), shown)
        self.assertIs(states.with_caret(shown, hidden), shown)
        with self.assertRaises(RuntimeError):
            states.with_caret(hidden, hidden.copy())

    def test_a_row_counts_as_text_only_when_nothing_differs_outside(self) -> None:
        row = {"status": "different", "outside_text_pixels": 0}
        self.assertEqual(states.verdict(row), "text_only")
        self.assertEqual(states.verdict({**row, "outside_text_pixels": 1}), "outside_text")
        self.assertEqual(states.verdict({"status": "exact"}), "exact")


class EvidenceTests(unittest.TestCase):
    def test_the_committed_results_are_of_the_committed_pictures(self) -> None:
        evidence = json.loads(
            (harness.ROOT / "tests/fidelity/components/evidence/states-v1.json").read_text())
        self.assertEqual(evidence["schema"], states.RESULTS_SCHEMA)
        self.assertTrue(evidence["complete"])
        self.assertEqual(evidence["reference"]["states_sha256"], harness.sha256_file(states.STATES))
        self.assertEqual(evidence["reference"]["manifest_sha256"], harness.sha256_file(harness.MANIFEST))
        self.assertEqual(evidence["reference"]["popup_provenance_sha256"],
                         harness.sha256_file(harness.POPUP_PAGES / "provenance.json"))
        self.assertEqual(evidence["summary"], states.summarize(evidence["results"]))
        pictures = {p["id"] for p in states.load_states()["pictures"]}
        drawn = {row["picture"] for row in evidence["results"]} - {None}
        self.assertEqual(drawn, pictures)


class PopupPagesTests(unittest.TestCase):
    def test_the_committed_pages_are_the_runners(self) -> None:
        provenance, fixtures = harness.load_popup_pages(harness.POPUP_PAGES / "pages")
        ids = {fixture["id"] for fixture in fixtures}
        self.assertIn("popup-dialog-open-light", ids)
        self.assertIn("popup-dialog-open-dark", ids)
        # Built from the sources beside them.
        for name, digest in provenance["inputs"].items():
            self.assertEqual(harness.sha256_file(harness.REFERENCE / name), digest, name)
        traces = harness.ROOT / "tests/fidelity/components/popup-traces.json"
        recorded = json.loads((harness.POPUP_PAGES / "traces-chromium.json").read_text())
        self.assertEqual(recorded["traces_sha256"], harness.sha256_file(traces))


if __name__ == "__main__":
    unittest.main()
