"""Reject abbreviated or mismatched evidence before publishing support counts."""
from __future__ import annotations

import unittest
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
