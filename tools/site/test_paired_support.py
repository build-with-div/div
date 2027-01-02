"""Reject abbreviated or mismatched evidence before publishing support counts."""
from __future__ import annotations

import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from tools.qualification import alpha_comparison as driver
from tools.site import paired_support as support


def frame(count):
    return {"status": "different" if count else "exact", "mismatched_pixels": count,
            "openui_rgba_sha256": str(count), "chromium_rgba_sha256": "0",
            "chromium_oracle_identity_sha256": "browser", "raster_configuration": "cpu"}


class PairedSupportTests(unittest.TestCase):
    def test_losses_survive_equal_total(self):
        keys = [("expanded", "profile", name) for name in "abcd"]
        before = dict(zip(keys, map(frame, (0, 10, 4, 1))))
        after = dict(zip(keys, map(frame, (1, 0, 5, 1))))
        result = support.compare(before, after)
        self.assertEqual(result["frames"], 4)
        self.assertEqual(result["frames_with_changed_pixels"], 3)
        self.assertEqual(result["exact_lost"], 1)
        self.assertEqual(result["exact_gained"], 1)
        self.assertEqual(result["further_from_chrome"], 2)

    def test_diagnostic_capture_uses_reviewed_driver_and_saves_diff(self):
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            capture = tree / driver.CAPTURE
            capture.parent.mkdir(parents=True)
            receipt = tree / "capture-harness.diff"

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=tree)

            git("init", "--quiet")
            git("config", "core.autocrlf", "false")
            capture.write_bytes(b"baseline\n")
            git("add", driver.CAPTURE.as_posix())
            base = git("write-tree").decode().strip()
            reviewed = b"process cleanup\n"
            with patch.object(driver, "BASE", base), patch.object(
                driver, "MAC_CLEANUP_SHA256", hashlib.sha256(reviewed).hexdigest()
            ):
                driver.pin_capture_harness(tree, tree)
                self.assertEqual(receipt.read_bytes(), b"")
                capture.write_bytes(reviewed)
                git("add", driver.CAPTURE.as_posix())
                driver.pin_capture_harness(tree, tree)
                self.assertEqual(capture.read_bytes(), b"baseline\n")
                self.assertIn(b"-process cleanup", receipt.read_bytes())
                capture.write_bytes(b"another change\n")
                with self.assertRaisesRegex(ValueError, "unreviewed"):
                    driver.pin_capture_harness(tree, tree)
                self.assertEqual(capture.read_bytes(), b"another change\n")

    def test_incomparable_pairs(self):
        original = {("expanded", "profile", "page"): frame(0)}
        with self.assertRaisesRegex(ValueError, "unpaired"):
            support.compare(original, {})
        for field in ("chromium_rgba_sha256", "chromium_oracle_identity_sha256", "raster_configuration"):
            changed = {key: dict(test, **{field: "changed"}) for key, test in original.items()}
            with self.assertRaisesRegex(ValueError, field):
                support.compare(original, changed)

    def test_reject_incomplete_inconsistent_and_duplicate_frames(self):
        for bad in (dict(frame(1), status="exact"), dict(frame(0), status="error"),
                    dict(frame(0), openui_rgba_sha256="other"), frame(-1)):
            with self.assertRaises(ValueError):
                support.check_case({}, "one", bad)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            support.check_case({"one": frame(0)}, "one", frame(0))
        support.check_case({}, "one", frame(0))


if __name__ == "__main__":
    unittest.main()
