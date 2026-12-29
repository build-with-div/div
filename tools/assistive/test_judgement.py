"""Replay driver decisions without starting a reader or a browser."""

from contextlib import redirect_stdout
from io import StringIO
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools.assistive import judgement, read_aloud, steps, transcript

HERE = Path(__file__).parent


class Review(unittest.TestCase):
    def test_tab_search_skips_the_panel(self):
        searches = [step for step in steps.load(HERE / "steps/settings.txt").steps if step.kind == "seek"]
        self.assertEqual([s.words() for s in searches], ["Profile", "Appearance"])
        for step in searches:
            name = step.words()
            self.assertFalse(judgement.matches(step.until, [name]))
            self.assertFalse(judgement.matches(step.until, [name + ", property page, Name"]))
            self.assertTrue(judgement.matches(step.until, ["tab control", name + ", tab, selected, 1 of 3"]))
            self.assertTrue(judgement.matches(step.until, [name, "page tab"]))

    def test_missing_target_is_reviewable_but_no_reader_or_demo_is_fatal(self):
        miss = ("Tab", "(never said in 6 presses; last: (nothing))")
        opening = ("the window opens", "Gallery")
        answer = ("Enter", "checked")
        failures, notes = judgement.classify([opening, miss, answer])
        self.assertEqual(failures, [])
        self.assertEqual(len(notes), 1)
        for lines in [[opening, miss], [opening, ("Tab", "(nothing)")],
                      [answer, ("Tab", "(the program ended with 0)")]]:
            self.assertTrue(judgement.classify(lines)[0])

    def test_only_paired_steps_count_and_a_reviewed_difference_is_checked(self):
        entries = [transcript.Entry("Header", heading=True), transcript.Entry("Tab", div="Name", chrome="Name"),
                   transcript.Entry("Space", div="pressed", chrome="on"), transcript.Entry("t", chrome="table")]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "tools/assistive"
            path = root / "expected/nvda/form.txt"
            path.parent.mkdir(parents=True)
            summary = root / "summary"
            with patch.dict(os.environ, GITHUB_STEP_SUMMARY=str(summary)), redirect_stdout(StringIO()):
                judgement.report("nvda", {"form": entries, "buttons": entries},
                                 {"form": "gallery", "buttons": "gallery"})
            self.assertIn("| gallery | 2 | 2 |", summary.read_text())
            self.assertIn("| form | 1 | 1 |", summary.read_text())
            self.assertFalse(judgement.check("nvda", "form", entries, root))
            path.write_text(transcript.write("form", ["about"], entries), encoding="utf-8")
            self.assertFalse(judgement.check("nvda", "form", entries, root))
            entries[2].div = "off"
            self.assertTrue(judgement.check("nvda", "form", entries, root))

    def test_chrome_and_reference_controls(self):
        gallery = HERE / "pages/gallery.html"
        command = read_aloud.chrome_command(Path("chrome"), gallery.resolve(), Path("profile"))
        self.assertIn("--test-type", command)
        self.assertIn("--disable-infobars", command)
        page = gallery.read_text(encoding="utf-8")
        self.assertRegex(page, r'id="r3"[^>]* disabled>')
        self.assertEqual(page.count('aria-valuenow="20"'), 1)
        self.assertEqual(page.count('aria-valuenow="70"'), 1)
        self.assertNotIn("Custom</div>", page)
        for name in ["gallery", "markdown", "log-viewer"]:
            html = (HERE / f"pages/{name}.html").read_text(encoding="utf-8")
            self.assertIn('src="tab-cycle.js"', html)
