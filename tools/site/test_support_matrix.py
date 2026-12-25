import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import support_matrix


def run_directory(root: Path, total: int) -> Path:
    run = root / "run"
    pages = {"wpt/css_box/a": "exact", "wpt/css_box/b": "different"}
    for test in pages:
        page = run / "p@1" / test
        page.mkdir(parents=True)
        (page / "test.html").write_text(
            '<style style="display:none!important">* { color: black }</style>'
            "<style>.a:hover { margin: 0; /* float: left; */ }</style>"
            '<div style="width: 1px"></div>',
            encoding="utf-8",
        )
    summary = {
        "commit": "c" * 40,
        "suite": "expanded",
        "results": {"exact": 1, "total": total},
        "profiles": [
            {
                "profile": "p@1",
                "device_scale": 1.0,
                "tests": [{"id": i, "status": s} for i, s in pages.items()],
            }
        ],
    }
    (run / "expanded-summary.json").write_text(json.dumps(summary), encoding="utf-8")
    return run


class SupportMatrixTest(unittest.TestCase):
    def test_counts_areas_and_declared_properties(self):
        with tempfile.TemporaryDirectory() as temp:
            run = support_matrix.read_run(run_directory(Path(temp), 2))
            data = support_matrix.summarize([run], ["width", "color", "float"], "2026-01-01")
        self.assertEqual(data["areas"][0]["profiles"], {"p@1": [1, 2]})
        self.assertEqual(data["properties"]["width"], [1, 2])
        self.assertEqual(data["properties"]["margin"], [1, 2])
        # Only the harness block and a comment name these.
        self.assertEqual(data["properties"]["color"], [0, 0])
        self.assertEqual(data["properties"]["float"], [0, 0])
        self.assertIn("| expanded | css_box | 1/2 |", support_matrix.table(data))

    def test_totals_that_differ_from_the_summary_fail(self):
        with tempfile.TemporaryDirectory() as temp:
            run = support_matrix.read_run(run_directory(Path(temp), 3))
            with self.assertRaises(SystemExit):
                support_matrix.summarize([run], [], "2026-01-01")


if __name__ == "__main__":
    unittest.main()
