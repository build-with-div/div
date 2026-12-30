"""Tests of tools/ci/cargo_test_report.py."""

from __future__ import annotations

import unittest

from tools.ci.cargo_test_report import read, report

PASSING = """\
   Compiling div-geometry v0.2.0 (/w/crates/div-geometry)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.21s
     Running unittests src/lib.rs (target/debug/deps/div_geometry-0123456789abcdef)

running 2 tests
test raster::tests::one ... ok
test raster::tests::two ... ignored, linux-oracle: FreeType raster

test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

"""

FAILING = """\
     Running tests/font_tests.rs (target/debug/deps/font_tests-fedcba9876543210)

running 3 tests
test good ... ok
test bad ... FAILED
test worse::case ... FAILED

failures:

---- bad stdout ----

thread 'bad' panicked at crates/div-text/tests/font_tests.rs:7:5:
assertion `left == right` failed
  left: 1
 right: 2
    indented output of the test

---- worse::case stdout ----
no

failures:
    bad
    worse::case

test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p div-text --test font_tests`
"""

CRASHED = """\
     Running tests\\crash.rs (target\\debug\\deps\\crash-00112233445566aa.exe)

running 2 tests
test first ... ok
error: test failed, to rerun pass `-p div-paint --test crash`
   Doc-tests div_paint

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"""


TWO_RESULTS = """\
   Doc-tests hello

running 2 tests
test src/lib.rs - a (line 3) - compile fail ... FAILED
test src/lib.rs - b (line 9) ... ok

failures:

---- src/lib.rs - a (line 3) stdout ----
Test compiled successfully, but it's marked `compile_fail`.

failures:
    src/lib.rs - a (line 3)

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s


running 1 test
test src/lib.rs - c (line 20) ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
"""


class CargoTestReport(unittest.TestCase):
    def test_a_passing_program_is_only_counted(self) -> None:
        text = report(read(PASSING))
        self.assertIn("1 test programs: 1 passed, 0 failed, 1 ignored.", text)
        self.assertNotIn("###", text)

    def test_failures_are_listed_once_and_output_is_not_taken_for_a_name(self) -> None:
        programs = read(PASSING + FAILING)
        self.assertEqual(programs[1].name, "font_tests: tests/font_tests.rs")
        self.assertEqual(programs[1].failures, ["bad", "worse::case"])
        text = report(programs)
        self.assertIn("2 test programs: 2 passed, 2 failed, 1 ignored.", text)
        self.assertEqual(text.count("- `bad`"), 1)

    def test_a_program_that_stopped_is_reported(self) -> None:
        programs = read(CRASHED)
        self.assertEqual(
            [program.name for program in programs],
            ["crash: tests\\crash.rs", "div_paint: documentation"],
        )
        self.assertFalse(programs[0].finished)
        self.assertIn("Stopped without a result", report(programs))

    def test_native_runs_and_skips_have_no_libtest_result_or_pass_credit(self) -> None:
        log = (
            "     Running tests/clipboard.rs (target/debug/deps/clipboard-0123456789abcdef)\n"
            "clipboard: skipped (no native runtime or display)\n"
            "     Running tests\\wake.rs (target\\debug\\deps\\wake-0123456789abcdef.exe)\n"
            "wake: ok (1 frame presented)\n"
        )
        text = report(read(log + PASSING))
        self.assertIn("3 test programs: 1 passed, 0 failed, 1 ignored.", text)
        self.assertIn("`clipboard`, `wake`", text)
        self.assertNotIn("Stopped", text)

    def test_native_error_and_incomplete_log_are_still_reported(self) -> None:
        log = "     Running tests/clipboard.rs (target/debug/deps/clipboard-0123456789abcdef)\n"
        for ending in ("", "error: test failed\n" + PASSING, "test copy ... FAILED\n" + PASSING):
            text = report(read(log + ending))
            self.assertIn("### clipboard:", text)
            self.assertIn("Stopped without a result", text)

    def test_a_second_result_does_not_hide_the_failures_of_the_first(self) -> None:
        text = report(read(TWO_RESULTS))
        self.assertIn("1 test programs: 2 passed, 1 failed, 0 ignored.", text)
        self.assertEqual(text.count("- `src/lib.rs - a (line 3)"), 1)

    def test_colors_do_not_hide_a_failure(self) -> None:
        colored = FAILING.replace("FAILED", "\x1b[31mFAILED\x1b[m")
        self.assertEqual(read(colored)[0].failures, ["bad", "worse::case"])

    def test_an_empty_log_is_not_a_pass(self) -> None:
        self.assertIn("nothing was tested", report(read("error: could not compile")))


if __name__ == "__main__":
    unittest.main()
