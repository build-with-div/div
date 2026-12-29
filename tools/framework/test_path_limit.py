"""How long a path Ninja takes on Windows, measured with Ninja itself.

`crates/div-cli/src/path_length.rs` tells users that Skia cannot be compiled in
a folder that is too deep. This holds its limit to what Ninja does with a header
that a compiler reports from its build folder, without compiling anything.
"""

import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SOURCE = (Path(__file__).resolve().parents[2] / "crates/div-cli/src/path_length.rs").read_text(encoding="utf-8")
LIMIT = int(re.search(r"pub const LIMIT: usize = (\d+);", SOURCE).group(1))
LONGEST = int(re.search(r"const HEADER: usize = (\d+);", SOURCE).group(1))
# A name as long as the longest one in Skia's folder, in folders as there.
HEADER = "one/two/three/".ljust(LONGEST - 2, "a") + ".h"
# Ninja reads the compiler's own words for a header, as `/showIncludes` has them.
RULES = """rule c
  command = cmd /c type headers.txt& echo done> $out
  deps = msvc
build out.txt: c
"""


@unittest.skipUnless(os.name == "nt" and shutil.which("ninja"), "needs Windows and Ninja")
class PathLimitTest(unittest.TestCase):
    def ninja_takes(self, length: int, root: Path) -> tuple[bool, str]:
        """Whether Ninja takes a header whose name, from a build folder in `root`, has this length."""
        header = root / "h" / HEADER
        header.parent.mkdir(parents=True, exist_ok=True)
        header.touch()
        way = f"../h/{HEADER}"
        build = root / ("b" * (length - len(str(root)) - 1 - 1 - len(way)))
        self.assertEqual(len(str(build / "x")) - 1 + len(way), length)
        build.mkdir(exist_ok=True)
        (build / "build.ninja").write_text(RULES, encoding="utf-8")
        (build / "headers.txt").write_text(f"Note: including file: {way}\n", encoding="utf-8")
        done = subprocess.run(["ninja", "-C", str(build)], capture_output=True, text=True)
        return done.returncode == 0, done.stdout + done.stderr

    def test_ninja_stops_one_character_after_the_limit(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            taken, output = self.ninja_takes(LIMIT, root)
            self.assertTrue(taken, output)
            taken, output = self.ninja_takes(LIMIT + 1, root)
            self.assertFalse(taken, output)
            self.assertIn("too long", output)


if __name__ == "__main__":
    unittest.main()
