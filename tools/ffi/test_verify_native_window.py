"""The native window check reads what the consumers print, and never guesses."""
from __future__ import annotations

import itertools
import re
import sys
import unittest
from pathlib import Path

# verify_native_window.py imports its neighbour verify_abi.py, as a script does.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import verify_native_window as check  # noqa: E402

# From hosted runs of 26 December 2026: Windows gives the windows the focus,
# Xvfb without a window manager does not.
ACTIVE = {
    "c": "native C: backend=2 frames=2 resized=1 input=5 focus=4 blur=3 window_focus=1",
    "cc": "native C++: backend=2 frames=2 input=3 focus=4 blur=3 window_focus=1",
}
INACTIVE = {
    "c": "native C: backend=2 frames=2 resized=1 input=5 focus=0 blur=0 window_focus=0",
    "cc": "native C++: backend=2 frames=2 input=3 focus=0 blur=0 window_focus=0",
}


def failures(suffix: str, stdout: str, require_active: bool, returncode: int | None = 0,
             backend: str = "software") -> list[str]:
    consumer = {
        "stdout": stdout,
        "returncode": returncode,
        "timed_out": returncode is None,
        "result": check.parse_result(suffix, stdout),
    }
    return check.consumer_failures(suffix, consumer, backend, require_active)


class ParseResultTest(unittest.TestCase):
    def test_reads_every_number(self) -> None:
        self.assertEqual(
            check.parse_result("c", ACTIVE["c"] + "\n"),
            {"backend": 2, "frames": 2, "resized": 1, "input": 5, "focus": 4, "blur": 3, "window_focus": 1},
        )
        self.assertEqual(
            check.parse_result("cc", INACTIVE["cc"] + "\n"),
            {"backend": 2, "frames": 2, "input": 3, "focus": 0, "blur": 0, "window_focus": 0},
        )

    def test_other_lines_may_surround_the_result(self) -> None:
        for suffix, line in ACTIVE.items():
            stdout = f"native: waiting for the system's focus\n{line}\nlibEGL warning\n"
            self.assertIsNotNone(check.parse_result(suffix, stdout))

    def test_a_missing_or_changed_line_is_no_result(self) -> None:
        for suffix, line in ACTIVE.items():
            fields = line.split()
            changed = [
                "",
                line + " more=1",
                "x" + line,
                line.replace("window_focus=1", "window_focus=2"),
                line.replace("focus=4", "focus="),
                line.replace("focus=4", "focus=-4"),
                line.replace("blur=3", "blurs=3"),
                f"{line}\n{line}",
                *(" ".join(fields[:index] + fields[index + 1:]) for index in range(len(fields))),
            ]
            for stdout in changed:
                with self.subTest(stdout=stdout):
                    self.assertIsNone(check.parse_result(suffix, stdout))
                    self.assertTrue(failures(suffix, stdout, False))
        self.assertIsNone(check.parse_result("c", ACTIVE["cc"]))
        self.assertIsNone(check.parse_result("cc", ACTIVE["c"]))

    def test_the_consumers_print_the_line_that_is_read(self) -> None:
        for suffix in check.RESULT_LINES:
            source = (check.ROOT / "examples/c/native" / f"window.{suffix}").read_text(encoding="utf-8")
            formats = re.findall(r'printf\("(native C(?:\+\+)?: backend=[^"]*)\\n"', source)
            self.assertEqual(len(formats), 1, suffix)
            numbers = itertools.count(0)
            line = re.sub(r"%(?:llu|u|d)", lambda _: str(min(next(numbers), 1)), formats[0])
            self.assertIsNotNone(check.parse_result(suffix, line), line)


class ConsumerFailuresTest(unittest.TestCase):
    def test_without_the_option_both_states_pass(self) -> None:
        for line in (ACTIVE, INACTIVE):
            for suffix in line:
                self.assertEqual(failures(suffix, line[suffix], False), [])

    def test_the_option_accepts_only_the_active_window(self) -> None:
        for suffix in ACTIVE:
            self.assertEqual(failures(suffix, ACTIVE[suffix], True), [])
            self.assertEqual(
                failures(suffix, INACTIVE[suffix], True),
                ["window_focus=0, not 1", "focus=0, not 4", "blur=0, not 3"],
            )
            # The focus came after the consumer's own steps.
            late = ACTIVE[suffix].replace(" focus=4 blur=3", " focus=1 blur=0")
            self.assertEqual(failures(suffix, late, True), ["focus=1, not 4", "blur=0, not 3"])

    def test_a_window_that_never_gets_the_focus_fails(self) -> None:
        for suffix, name in (("c", "C"), ("cc", "C++")):
            source = (check.ROOT / "examples/c/native" / f"window.{suffix}").read_text(encoding="utf-8")
            waiting = f"native {name}: waiting for the system's focus"
            self.assertIn(waiting, source)
            self.assertEqual(
                failures(suffix, waiting + "\n", True, returncode=None),
                [
                    "it did not exit in time",
                    "its window appeared and never got the system's focus",
                    "no single result line of the expected form",
                ],
            )

    def test_a_good_line_does_not_excuse_the_rest(self) -> None:
        for suffix, line in ACTIVE.items():
            self.assertEqual(failures(suffix, line, True, returncode=1), ["exit code 1"])
            self.assertEqual(failures(suffix, line, True, returncode=None), ["it did not exit in time"])
            self.assertEqual(failures(suffix, line, True, backend="opengl"), ["backend=2, not 1"])
            self.assertEqual(
                failures(suffix, line.replace("frames=2", "frames=1"), True), ["frames=1, not 2 or more"]
            )


if __name__ == "__main__":
    unittest.main()
