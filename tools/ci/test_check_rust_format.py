"""Tests for tools/ci/check_rust_format.py.

They build small temporary Git repositories and never read Div's own source.
Tests marked "real rustfmt" use the pinned toolchain (RUST_FORMAT_TOOLCHAIN_BIN,
else `rustup which --toolchain 1.94.1 rustfmt`) and fail, rather than skip,
when it is missing. The others use a fake rustfmt next to the real cargo.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from unittest import mock
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_rust_format as crf  # noqa: E402

TOOLCHAIN = "1.94.1"


def real_toolchain_bin() -> Path:
    configured = os.environ.get("RUST_FORMAT_TOOLCHAIN_BIN")
    if configured:
        return Path(configured)
    result = subprocess.run(
        ["rustup", "which", "--toolchain", TOOLCHAIN, "rustfmt"], capture_output=True, text=True
    )
    if result.returncode != 0:
        raise AssertionError(f"rustfmt {TOOLCHAIN} is required for these tests")
    return Path(result.stdout.strip()).parent


FAKE_RUSTFMT = """#!/usr/bin/env python3
import os, signal, sys, time
MODE = {mode!r}
args = sys.argv[1:]
if args == ["--version"]:
    print("rustfmt 1.8.0-stable (fake)")
    sys.exit(0)
listing = "-v" in args
if listing:
    root = args[-1]
    if MODE == "abort-listing":
        os.kill(os.getpid(), signal.SIGABRT)
    if MODE == "kill-listing":
        os.kill(os.getpid(), signal.SIGKILL)
    if MODE == "sleep":
        time.sleep(30)
    print("Formatting " + root)
    if MODE != "omit-module":
        print("Formatting " + os.path.join(os.path.dirname(root), "inner.rs"))
    sys.exit(0)
data = sys.stdin.buffer.read()
if MODE == "memory" and sys.platform == "darwin":
    # Memory counts there once it is in use, not when it is asked for.
    hog = b"x" * (1 << 30)
    time.sleep(30)
elif MODE == "memory":
    hog = bytearray(1 << 34)
if MODE == "slow":
    time.sleep(0.5)
if MODE in ("abort-check", "kill-check"):
    sys.stdout.buffer.write(data)
    sys.stdout.flush()
    os.kill(os.getpid(), signal.SIGABRT if MODE == "abort-check" else signal.SIGKILL)
data = data.replace(b"FAKE_UNFORMATTED", b"formatted")
if MODE != "ignore-probe":
    data = data.replace(b"fn  rust_format_probe ( ) {{ }}", b"fn rust_format_probe() {{}}")
sys.stdout.buffer.write(data)
"""

CLEAN_LIB = "mod inner;\n\npub fn add(a: u32, b: u32) -> u32 {\n    a + b\n}\n"
CLEAN_INNER = "pub fn one() -> u32 {\n    1\n}\n"
UNFORMATTED = "pub fn one()->u32{1}\n"
TEST_RULINGS = [f"T-{n}" for n in range(1, 10)] + [f"orch-test-{n}" for n in range(1, 10)] + ["R-1", "R-2"]


class Repo:
    """A temporary Git repository with one package, `demo`."""

    def __init__(self, root: Path, edition: str = "2021") -> None:
        self.root = root
        subprocess.run(["git", "init", "-q", str(root)], check=True)
        self.write(
            "Cargo.toml",
            f'[package]\nname = "demo"\nversion = "0.1.0"\nedition = "{edition}"\n\n[workspace]\n',
        )
        self.write("src/lib.rs", CLEAN_LIB)
        self.write("src/inner.rs", CLEAN_INNER)
        self.write(crf.ROOT_CONFIG, "# rustfmt's defaults\n")
        self.write(crf.NOT_VISITED_LIST, "# path ruling reason\n")
        self.write(crf.RULINGS_LIST, "# ruling summary\n" + "".join(f"{ruling} test ruling\n" for ruling in TEST_RULINGS))
        self.write(crf.BASELINE, "# path sha256 group ruling\n")
        self.write(crf.LISTING_LIMIT_LIST, "# root ruling reason\n")
        self.write(crf.STDIN_LIST, "# path edition ruling reason\n")
        self.write(crf.VENDORED_LIST, "# vendor/<crate>/ ruling reason\n")

    def write(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8", newline="\n")
        subprocess.run(["git", "add", "--", path], cwd=self.root, check=True)

    def commit(self, message: str) -> str:
        subprocess.run(
            ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", message],
            cwd=self.root, check=True,
        )
        return subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=self.root, check=True, capture_output=True, text=True
        ).stdout.strip()

    def sha(self, path: str) -> str:
        return hashlib.sha256((self.root / path).read_bytes()).hexdigest()


class Base(unittest.TestCase):
    real_bin: Path

    @classmethod
    def setUpClass(cls) -> None:
        cls.real_bin = real_toolchain_bin()

    def setUp(self) -> None:
        self.temp = Path(tempfile.mkdtemp(prefix="crf-test-"))
        self.addCleanup(shutil.rmtree, self.temp, True)
        self.repo = Repo(self.temp / "repo")

    def fake_bin(self, mode: str) -> Path:
        directory = self.temp / f"fake-{mode}"
        directory.mkdir()
        fake = directory / "rustfmt"
        fake.write_text(FAKE_RUSTFMT.format(mode=mode), encoding="utf-8")
        fake.chmod(0o755)
        for tool in ("cargo", "rustc"):
            (directory / tool).symlink_to(self.real_bin / tool)
        return directory

    def run_check(self, toolchain_bin: Path | None = None, *extra: str) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = crf.main(
                ["--toolchain-bin", str(toolchain_bin or self.real_bin), "--repo", str(self.repo.root), *extra]
            )
        return code, out.getvalue()

    def assertFails(self, output: str, *needles: str) -> None:
        self.assertIn("rust-format: FAIL", output)
        for needle in needles:
            self.assertIn(needle, output)


class RealRustfmt(Base):
    def test_clean_package_with_listed_include_passes(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + '\ninclude!("generated.rs");\n')
        self.repo.write("src/generated.rs", "pub fn g() {}\n")
        self.repo.write(crf.NOT_VISITED_LIST, "src/generated.rs T-1 include! from lib.rs\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("rust-format: OK", output)
        self.assertIn("1 roots (0 listing-limit), 2 visited files, 0 more from stdin (0 listed), 0 vendored directories (0 files), 2 checks of 2 planned", output)

    def test_unformatted_root_fails(self) -> None:
        self.repo.write("src/lib.rs", "mod inner;\npub fn add(a:u32,b:u32)->u32{a+b}\n")
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/lib.rs (edition 2021): not formatted")

    def test_unformatted_module_fails(self) -> None:
        self.repo.write("src/inner.rs", UNFORMATTED)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/inner.rs (edition 2021): not formatted")

    def test_unlisted_unvisited_file_fails(self) -> None:
        self.repo.write("src/orphan.rs", CLEAN_INNER)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/orphan.rs: skipped: not visited and not listed")

    def test_source_lines_that_look_like_verbose_output_add_nothing(self) -> None:
        repo = self.repo.root
        lines = [
            f"// Formatting {repo}/src/orphan.rs",
            f"Formatting {repo}/src/orphan.rs",
            f"Formatting {tempfile.gettempdir()}/fmt-{'0' * 32}-x/r/src/orphan.rs",
            f"Formatting {tempfile.gettempdir()}/fmt-{'5f' * 16}-abcdefgh/r/src/orphan.rs",
        ]
        text = "pub const SPOOF: &str = r#\"\n" + "\n".join(lines) + "\n\"#;\n"
        self.repo.write("src/inner.rs", text)
        self.repo.write("src/orphan.rs", CLEAN_INNER)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/orphan.rs: skipped: not visited and not listed")
        self.assertNotIn("src/inner.rs", output)

    def test_listing_runs_in_the_random_copy(self) -> None:
        env = crf.tool_env(self.real_bin)
        work = Path(tempfile.mkdtemp(prefix="fmt-" + "ab" * 16 + "-"))
        self.addCleanup(shutil.rmtree, work, True)
        tracked = crf.git_files(self.repo.root)
        copy = crf.copy_for_listing(self.repo.root, crf.listing_files(tracked), work / "r")
        self.assertEqual(copy, (work / "r").resolve())
        report = crf.Report()
        root = crf.Root("src/lib.rs", "2021", "demo", "lib")
        visited = crf.list_visited(self.real_bin / "rustfmt", root, copy, crf.Limits(), env, report)
        self.assertEqual(report.failures, [])
        self.assertEqual(visited, {"src/lib.rs", "src/inner.rs"})

    def test_the_copy_holds_separate_files(self) -> None:
        self.repo.write("rustfmt.toml", "edition = \"2021\"\n")
        self.repo.write("notes.txt", "not copied\n")
        work = Path(tempfile.mkdtemp(prefix="crf-copy-"))
        self.addCleanup(shutil.rmtree, work, True)
        tracked = crf.git_files(self.repo.root)
        files = crf.listing_files(tracked)
        self.assertEqual(files, {"src/lib.rs", "src/inner.rs", "rustfmt.toml"})
        copy = crf.copy_for_listing(self.repo.root, files, work / "r")
        for path in files:
            original, copied = self.repo.root / path, copy / path
            self.assertFalse(copied.is_symlink())
            self.assertNotEqual(os.stat(original).st_ino, os.stat(copied).st_ino)
            before = original.read_bytes()
            copied.write_bytes(b"changed\n")
            self.assertEqual(original.read_bytes(), before)
        self.assertFalse((copy / "notes.txt").exists())

    def test_path_module_to_a_non_rs_file_fails_closed(self) -> None:
        self.repo.write("src/lib.rs", "#[path = \"gen.inc\"]\nmod generated;\nmod inner;\n")
        self.repo.write("src/gen.inc", CLEAN_INNER)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/lib.rs (edition 2021): listing: rustfmt exited")

    def test_two_editions_and_a_path_dependency(self) -> None:
        self.repo.write(
            "Cargo.toml",
            '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2021"\n\n'
            '[dependencies]\nhelper = { path = "deps/helper" }\n\n[workspace]\nexclude = ["deps/helper"]\n',
        )
        self.repo.write(
            "deps/helper/Cargo.toml",
            '[package]\nname = "helper"\nversion = "0.1.0"\nedition = "2018"\n\n[workspace]\n',
        )
        self.repo.write("deps/helper/src/lib.rs", UNFORMATTED)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL deps/helper/src/lib.rs (edition 2018): not formatted")
        self.repo.write("deps/helper/src/lib.rs", CLEAN_INNER)
        code, output = self.run_check()
        self.assertEqual(code, 0, output)

    def test_root_rustfmt_toml_applies_and_nested_ones_fail(self) -> None:
        self.repo.write("rustfmt.toml", "hard_tabs = true\n")
        self.repo.write("src/inner.rs", "pub fn one() -> u32 {\n\t1\n}\n")
        self.repo.write("src/lib.rs", CLEAN_LIB.replace("    a + b", "\ta + b"))
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.repo.write("src/rustfmt.toml", "hard_tabs = false\n")
        code, output = self.run_check()
        self.assertFails(output, "FAIL src/rustfmt.toml: nested rustfmt configuration over visited files")

    def test_nested_rustfmt_toml_without_visited_files_is_allowed(self) -> None:
        self.repo.write("vendor/other/rustfmt.toml", "hard_tabs = true\n")
        self.repo.write("vendor/other/lib.rs", "fn x(){}\n")
        self.repo.write(crf.NOT_VISITED_LIST, "vendor/other/lib.rs T-5 vendored, not a root\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)

    def test_path_module_through_a_parent_directory_is_visited(self) -> None:
        self.repo.write("src/lib.rs", "mod inner;\n#[path = \"../extra/x.rs\"]\nmod x;\n")
        self.repo.write("extra/x.rs", UNFORMATTED)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL extra/x.rs (edition 2021): not formatted")
        self.assertNotIn("outside the copy", output)

    def test_path_module_leaving_the_copy_fails(self) -> None:
        env = crf.tool_env(self.real_bin)
        work = Path(tempfile.mkdtemp(prefix="crf-outside-"))
        self.addCleanup(shutil.rmtree, work, True)
        self.repo.write("src/lib.rs", "mod inner;\n#[path = \"../../outside.rs\"]\nmod outside;\n")
        tracked = crf.git_files(self.repo.root)
        copy = crf.copy_for_listing(self.repo.root, crf.listing_files(tracked), work / "r")
        (work / "outside.rs").write_text(CLEAN_INNER, encoding="utf-8")
        report = crf.Report()
        root = crf.Root("src/lib.rs", "2021", "demo", "lib")
        visited = crf.list_visited(self.real_bin / "rustfmt", root, copy, crf.Limits(), env, report)
        self.assertIsNone(visited)
        self.assertEqual(report.failures, ["FAIL src/lib.rs (edition 2021): listing: rustfmt named a path outside the copy"])

    def test_path_module_in_a_subdirectory_is_visited(self) -> None:
        self.repo.write("src/lib.rs", "mod inner;\nmod tabs;\n")
        self.repo.write("src/tabs.rs", "#[path = \"tabs/body.rs\"]\nmod body;\n")
        self.repo.write("src/tabs/body.rs", UNFORMATTED)
        code, output = self.run_check()
        self.assertFails(output, "FAIL src/tabs/body.rs (edition 2021): not formatted")

    def test_skip_attributes(self) -> None:
        self.repo.write("src/lib.rs", "mod inner;\nmod inner_skip;\n#[rustfmt::skip]\nmod skipped;\n")
        self.repo.write("src/skipped.rs", UNFORMATTED)
        self.repo.write("src/inner_skip.rs", "#![rustfmt::skip]\nmod child;\n" + UNFORMATTED)
        self.repo.write("src/inner_skip/child.rs", CLEAN_INNER)
        code, output = self.run_check()
        self.assertEqual(code, 1)
        # rustfmt does not visit a file under either skip attribute.
        self.assertFails(output, "FAIL src/skipped.rs: skipped: not visited and not listed")
        self.assertFails(output, "FAIL src/inner_skip.rs: skipped: not visited and not listed")
        # A module declared in a skipped file is not visited either.
        self.assertFails(output, "FAIL src/inner_skip/child.rs: skipped: not visited and not listed")
        self.repo.write(
            crf.NOT_VISITED_LIST,
            "src/skipped.rs T-2 outer rustfmt::skip in lib.rs\n"
            "src/inner_skip.rs T-3 inner rustfmt::skip\n"
            "src/inner_skip/child.rs T-4 declared in a skipped file\n",
        )
        code, output = self.run_check()
        self.assertEqual(code, 0, output)

    def test_build_script_example_and_bench_are_roots(self) -> None:
        self.repo.write("build.rs", UNFORMATTED.replace("one", "main"))
        self.repo.write("examples/e.rs", "fn main(){}\n")
        self.repo.write("benches/b.rs", "fn main(){}\n")
        code, output = self.run_check()
        self.assertEqual(code, 1)
        for path in ("build.rs", "examples/e.rs", "benches/b.rs"):
            self.assertIn(f"FAIL {path} (edition 2021): not formatted", output)

    def test_baseline(self) -> None:
        self.repo.write("src/inner.rs", UNFORMATTED)
        sha = self.repo.sha("src/inner.rs")
        replacement = self.temp / "replacement.txt"
        replacement.write_text("src/inner.rs\n", encoding="utf-8")
        entry = f"src/inner.rs {sha} replacement R-1\n"
        self.repo.write(crf.BASELINE, entry)
        code, output = self.run_check(None, "--replacement-list", str(replacement))
        self.assertEqual(code, 0, output)
        # Group not confirmed: no list given.
        code, output = self.run_check()
        self.assertFails(output, "its list is missing")
        # Not in the group's list.
        other = self.temp / "other.txt"
        other.write_text("src/lib.rs\n", encoding="utf-8")
        code, output = self.run_check(None, "--replacement-list", str(other))
        self.assertFails(output, "the replacement list does not hold it")
        # Unknown group.
        self.repo.write(crf.BASELINE, f"src/inner.rs {sha} other R-1\n")
        code, output = self.run_check(None, "--replacement-list", str(replacement))
        self.assertFails(output, "baseline group 'other'")
        # Wrong hash.
        self.repo.write(crf.BASELINE, f"src/inner.rs {'0' * 64} replacement R-1\n")
        code, output = self.run_check(None, "--replacement-list", str(replacement))
        self.assertFails(output, "baselined file changed")
        # Listed twice.
        self.repo.write(crf.BASELINE, entry + entry)
        code, output = self.run_check(None, "--replacement-list", str(replacement))
        self.assertFails(output, "is listed twice")
        # Now formatted.
        self.repo.write("src/inner.rs", CLEAN_INNER)
        self.repo.write(crf.BASELINE, f"src/inner.rs {self.repo.sha('src/inner.rs')} replacement R-1\n")
        code, output = self.run_check(None, "--replacement-list", str(replacement))
        self.assertFails(output, "is now formatted: remove its line")

    def test_baseline_may_only_shrink(self) -> None:
        self.repo.write("src/inner.rs", UNFORMATTED)
        self.repo.write("src/lib.rs", "mod inner;\nmod other;\n")
        self.repo.write("src/other.rs", UNFORMATTED.replace("one", "two"))
        replacement = self.temp / "replacement.txt"
        replacement.write_text("src/inner.rs\nsrc/other.rs\n", encoding="utf-8")
        first = f"src/inner.rs {self.repo.sha('src/inner.rs')} replacement R-1\n"
        second = f"src/other.rs {self.repo.sha('src/other.rs')} replacement R-2\n"
        (self.repo.root / crf.BASELINE).unlink()
        subprocess.run(["git", "rm", "-q", "--cached", crf.BASELINE], cwd=self.repo.root, check=True)
        empty_base = self.repo.commit("no baseline yet")
        self.repo.write(crf.BASELINE, first + second)
        code, output = self.run_check(None, "--replacement-list", str(replacement), "--base-ref", empty_base)
        self.assertEqual(code, 0, output)
        self.assertIn(f"has no {crf.BASELINE}: 2 initial entries", output)
        self.repo.write(crf.BASELINE, first)
        self.repo.write("src/other.rs", CLEAN_INNER.replace("one", "two"))
        one_entry = self.repo.commit("baseline with one entry")
        self.repo.write("src/other.rs", UNFORMATTED.replace("one", "two"))
        self.repo.write(crf.BASELINE, first + f"src/other.rs {self.repo.sha('src/other.rs')} replacement R-2\n")
        code, output = self.run_check(None, "--replacement-list", str(replacement), "--base-ref", one_entry)
        self.assertFails(output, f"FAIL src/other.rs: new line in {crf.BASELINE}: it may only shrink")

    def test_baseline_lines_kept_from_the_base_are_frozen(self) -> None:
        self.repo.write("src/inner.rs", UNFORMATTED)
        lists = self.temp / "list.txt"
        lists.write_text("src/inner.rs\n", encoding="utf-8")
        groups = ("--replacement-list", str(lists), "--frozen-list", str(lists))
        self.repo.write(crf.BASELINE, f"src/inner.rs {self.repo.sha('src/inner.rs')} replacement R-1\n")
        base = self.repo.commit("baseline")
        code, output = self.run_check(None, *groups, "--base-ref", base)
        self.assertEqual(code, 0, output)
        # An edited, still unformatted file with its digest rewritten on the same line.
        self.repo.write("src/inner.rs", UNFORMATTED.replace("1", "2"))
        self.repo.write(crf.BASELINE, f"src/inner.rs {self.repo.sha('src/inner.rs')} replacement R-1\n")
        code, output = self.run_check(None, *groups)
        self.assertEqual(code, 0, output)
        code, output = self.run_check(None, *groups, "--base-ref", base)
        self.assertFails(output, f"FAIL src/inner.rs: baseline line differs from {base[:12]}'s")
        # The same file moved to the other group.
        self.repo.write("src/inner.rs", UNFORMATTED)
        self.repo.write(crf.BASELINE, f"src/inner.rs {self.repo.sha('src/inner.rs')} frozen-R7 R-1\n")
        code, output = self.run_check(None, *groups, "--base-ref", base)
        self.assertFails(output, "baseline line differs")

    def test_new_list_lines_against_the_base(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + '\ninclude!("generated.rs");\n')
        self.repo.write("src/generated.rs", "pub fn g() {}\n")
        self.repo.write(crf.STDIN_LIST, "src/generated.rs 2021 orch-test-5 include! from lib.rs\n")
        base = self.repo.commit("lists")
        code, output = self.run_check(None, "--base-ref", base)
        self.assertEqual(code, 0, output)
        self.assertIn("0 failures, 0 new list lines since the base", output)
        # A new exemption is shown for review.
        self.repo.write("src/unreached.rs", UNFORMATTED)
        self.repo.write(crf.NOT_VISITED_LIST, "src/unreached.rs T-1 not compiled\n")
        code, output = self.run_check(None, "--base-ref", base)
        self.assertEqual(code, 0, output)
        self.assertIn(f"note: new line in {crf.NOT_VISITED_LIST} since {base[:12]}: src/unreached.rs", output)
        self.assertIn("1 new list lines since the base", output)
        # The listing-limit list may only shrink.
        self.repo.write(crf.LISTING_LIMIT_LIST, "src/lib.rs orch-test-1 rustfmt aborts on a module\n")
        code, output = self.run_check(None, "--base-ref", base)
        self.assertFails(output, f"FAIL src/lib.rs: new line in {crf.LISTING_LIMIT_LIST}: it may only shrink")

    def test_every_list_line_cites_a_listed_ruling(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + '\ninclude!("generated.rs");\n')
        self.repo.write("src/generated.rs", "pub fn g() {}\n")
        self.repo.write("vendor/up-v1/src/lib.rs", CLEAN_INNER)
        for name, text in (
            (crf.NOT_VISITED_LIST, "src/generated.rs NOPE-1 include! from lib.rs\n"),
            (crf.STDIN_LIST, "src/generated.rs 2021 NOPE-1 include! from lib.rs\n"),
            (crf.VENDORED_LIST, "vendor/up-v1/ NOPE-1 vendored\n"),
            (crf.LISTING_LIMIT_LIST, "src/lib.rs NOPE-1 aborts\n"),
            (crf.BASELINE, f"src/inner.rs {self.repo.sha('src/inner.rs')} replacement NOPE-1\n"),
        ):
            with self.subTest(name=name):
                original = (self.repo.root / name).read_text(encoding="utf-8")
                self.repo.write(name, text)
                code, output = self.run_check()
                self.assertEqual(code, 1)
                self.assertFails(output, f"{name}: ruling 'NOPE-1' is not on {crf.RULINGS_LIST}")
                self.repo.write(name, original)

    def test_a_ruling_must_be_on_the_base_rulings_list(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + '\ninclude!("generated.rs");\n')
        self.repo.write("src/generated.rs", "pub fn g() {}\n")
        self.repo.write(crf.NOT_VISITED_LIST, "src/generated.rs T-1 include! from lib.rs\n")
        base = self.repo.commit("rulings")
        # A pull request that adds a ruling and cites it at once.
        rulings = (self.repo.root / crf.RULINGS_LIST).read_text(encoding="utf-8")
        self.repo.write(crf.RULINGS_LIST, rulings + "NEW-1 granted in the same change\n")
        self.repo.write(crf.NOT_VISITED_LIST, "src/generated.rs NEW-1 include! from lib.rs\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        code, output = self.run_check(None, "--base-ref", base)
        self.assertFails(output, f"FAIL src/generated.rs: {crf.NOT_VISITED_LIST}: ruling 'NEW-1' is not on the base's {crf.RULINGS_LIST}: land it first")
        # Once the ruling is on the base, the line passes.
        with_ruling = self.repo.commit("the ruling lands")
        code, output = self.run_check(None, "--base-ref", with_ruling)
        self.assertEqual(code, 0, output)

    def test_rulings_list_is_required(self) -> None:
        (self.repo.root / crf.RULINGS_LIST).unlink()
        subprocess.run(["git", "rm", "-q", "--cached", crf.RULINGS_LIST], cwd=self.repo.root, check=True)
        code, output = self.run_check()
        self.assertFails(output, f"FAIL {crf.RULINGS_LIST}: missing")

    def test_configurations_outside_the_checkout_do_not_apply(self) -> None:
        # rustfmt reads these when the checkout has no configuration of its own.
        narrow = "max_width = 40\n"
        (self.temp / "rustfmt.toml").write_text(narrow, encoding="utf-8")
        home = self.temp / "home"
        (home / ".config" / "rustfmt").mkdir(parents=True)
        (home / ".config" / "rustfmt" / "rustfmt.toml").write_text(narrow, encoding="utf-8")
        (home / ".rustfmt.toml").write_text(narrow, encoding="utf-8")
        self.repo.write("src/inner.rs", "pub fn one() -> u32 {\n    first_value() + second_value()\n}\n")
        with mock.patch.dict(os.environ, {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config")}):
            code, output = self.run_check()
            self.assertEqual(code, 0, output)
            # Without its own configuration the check refuses to run.
            (self.repo.root / crf.ROOT_CONFIG).unlink()
            subprocess.run(["git", "rm", "-q", "--cached", crf.ROOT_CONFIG], cwd=self.repo.root, check=True)
            code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn(f"rust-format: FAIL: the repository root needs a tracked {crf.ROOT_CONFIG}", output)

    def test_root_configuration_rules(self) -> None:
        for path, text, needle in (
            (crf.ROOT_CONFIG, "wrap_comments = true\n", "wrap_comments and normalize_comments must stay off"),
            (crf.ROOT_CONFIG, "normalize_comments = true\n", "wrap_comments and normalize_comments must stay off"),
            (".rustfmt.toml", "# second\n", "FAIL .rustfmt.toml: a second root configuration"),
        ):
            with self.subTest(text=text):
                self.repo.write(path, text)
                code, output = self.run_check()
                self.assertEqual(code, 1)
                self.assertFails(output, needle)
                self.repo.write(crf.ROOT_CONFIG, "# rustfmt's defaults\n")
                if path != crf.ROOT_CONFIG:
                    (self.repo.root / path).unlink()
                    subprocess.run(["git", "rm", "-q", "--cached", path], cwd=self.repo.root, check=True)

    def test_not_visited_list(self) -> None:
        (self.repo.root / crf.NOT_VISITED_LIST).unlink()
        subprocess.run(["git", "rm", "-q", "--cached", crf.NOT_VISITED_LIST], cwd=self.repo.root, check=True)
        code, output = self.run_check()
        self.assertFails(output, f"FAIL {crf.NOT_VISITED_LIST}: missing")
        for text, needle in (
            ("src/gone.rs T-1 reason\n", "listed in tools/ci/rust-format-not-visited.txt but not tracked"),
            ("src/inner.rs T-1 reason\n", "but visited"),
            ("src/*.rs T-1 reason\n", "patterns are not allowed"),
            ("src/inner.rs T-1\n", "expected 3 fields"),
            ("src/x.rs T-1 a\nsrc/x.rs T-1 b\n", "is listed twice"),
        ):
            with self.subTest(text=text):
                self.repo.write(crf.NOT_VISITED_LIST, text)
                code, output = self.run_check()
                self.assertFails(output, needle)

    def test_listing_limit_root_whose_listing_succeeds_fails(self) -> None:
        self.repo.write(crf.LISTING_LIMIT_LIST, "src/lib.rs orch-test-1 rustfmt aborts on a module\n")
        code, output = self.run_check()
        self.assertEqual(code, 1)
        self.assertFails(output, f"FAIL src/lib.rs (edition 2021): listing now succeeds: remove its line from {crf.LISTING_LIMIT_LIST}")

    def test_listing_limit_entry_must_be_a_root(self) -> None:
        self.repo.write(crf.LISTING_LIMIT_LIST, "src/inner.rs orch-test-1 not a root\n")
        code, output = self.run_check()
        self.assertFails(output, f"FAIL src/inner.rs: listed in {crf.LISTING_LIMIT_LIST} but not a target root")
        self.repo.write(crf.LISTING_LIMIT_LIST, "src/lib.rs no-reason\n")
        code, output = self.run_check()
        self.assertFails(output, "expected 3 fields")

    def test_listing_limit_list_is_required(self) -> None:
        (self.repo.root / crf.LISTING_LIMIT_LIST).unlink()
        subprocess.run(["git", "rm", "-q", "--cached", crf.LISTING_LIMIT_LIST], cwd=self.repo.root, check=True)
        code, output = self.run_check()
        self.assertFails(output, f"FAIL {crf.LISTING_LIMIT_LIST}: missing")

    def test_stdin_list_checks_a_file_no_root_reaches(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + '\ninclude!("generated.rs");\n')
        self.repo.write("src/generated.rs", "pub fn g() {}\n")
        self.repo.write(crf.STDIN_LIST, "src/generated.rs 2021 orch-test-5 include! from lib.rs\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("2 visited files, 1 more from stdin (1 listed), 0 vendored directories (0 files), 3 checks of 3 planned", output)
        self.repo.write("src/generated.rs", UNFORMATTED)
        code, output = self.run_check()
        self.assertFails(output, "FAIL src/generated.rs (edition 2021): not formatted")
        self.repo.write("src/generated.rs", "pub fn g() {}\n")
        self.repo.write(crf.STDIN_LIST, "src/generated.rs 2024 orch-test-5 checked with its listed edition\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)

    def test_stdin_file_that_opts_out_of_formatting_fails(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + '\ninclude!("generated.rs");\n')
        self.repo.write(crf.STDIN_LIST, "src/generated.rs 2021 orch-test-5 include! from lib.rs\n")
        for skip in ("#![rustfmt::skip]\n", "#![cfg_attr(rustfmt, rustfmt::skip)]\n"):
            with self.subTest(skip=skip):
                self.repo.write("src/generated.rs", skip + UNFORMATTED)
                code, output = self.run_check()
                self.assertEqual(code, 1)
                self.assertFails(
                    output,
                    "FAIL src/generated.rs (edition 2021): rustfmt did not format a probe item: the file opts out of formatting",
                )
        # An item-level skip is allowed, as in a visited file.
        self.repo.write("src/generated.rs", "#[rustfmt::skip]\npub fn g()->u32{1}\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)

    def test_stdin_list_entries(self) -> None:
        self.repo.write("src/standalone.rs", CLEAN_INNER)
        for text, needle in (
            ("src/inner.rs 2021 orch-test-5 visited by lib.rs\n",
             f"FAIL src/inner.rs: listed in {crf.STDIN_LIST} but visited: remove its line"),
            ("src/gone.rs 2021 orch-test-5 gone\n", f"listed in {crf.STDIN_LIST} but not a tracked .rs file"),
            ("src/standalone.rs 2030 orch-test-5 bad edition\n", "edition '2030' is not one of"),
            ("src/standalone.rs 2021 orch-test-5\n", "expected 4 fields"),
            ("src/*.rs 2021 orch-test-5 pattern\n", "patterns are not allowed"),
        ):
            with self.subTest(text=text):
                self.repo.write(crf.STDIN_LIST, text)
                code, output = self.run_check()
                self.assertFails(output, needle)
        self.repo.write(crf.STDIN_LIST, "src/standalone.rs 2021 orch-test-5 standalone\n")
        self.repo.write(crf.NOT_VISITED_LIST, "src/standalone.rs T-1 standalone\n")
        code, output = self.run_check()
        self.assertFails(output, f"listed in both {crf.NOT_VISITED_LIST} and {crf.STDIN_LIST}")

    def test_stdin_list_is_required(self) -> None:
        (self.repo.root / crf.STDIN_LIST).unlink()
        subprocess.run(["git", "rm", "-q", "--cached", crf.STDIN_LIST], cwd=self.repo.root, check=True)
        code, output = self.run_check()
        self.assertFails(output, f"FAIL {crf.STDIN_LIST}: missing")

    def test_separate_workspace_is_a_root(self) -> None:
        self.repo.write(
            "tool/Cargo.toml",
            '[package]\nname = "tool"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n',
        )
        self.repo.write("tool/src/main.rs", "fn main() {}\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("2 roots (0 listing-limit), 3 visited files", output)
        self.repo.write("tool/src/main.rs", "fn main(){}\n")
        code, output = self.run_check()
        self.assertFails(output, "FAIL tool/src/main.rs (edition 2024): not formatted")

    def test_workspace_member_manifest_is_not_a_second_root(self) -> None:
        self.repo.write(
            "Cargo.toml",
            '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2021"\n\n[workspace]\nmembers = ["member"]\n',
        )
        self.repo.write("member/Cargo.toml", '[package]\nname = "member"\nversion = "0.1.0"\nedition = "2021"\n')
        self.repo.write("member/src/lib.rs", "pub fn m() {}\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("2 roots (0 listing-limit), 3 visited files", output)

    def test_vendored_directory_is_excluded(self) -> None:
        self.repo.write("vendor/up-v1/Cargo.toml", '[package]\nname = "up"\nversion = "1.0.0"\nedition = "2018"\n\n[workspace]\n')
        self.repo.write("vendor/up-v1/src/lib.rs", UNFORMATTED)
        self.repo.write("vendor/up-v1/src/extra.rs", UNFORMATTED)
        self.repo.write("vendor/up-v1/rustfmt.toml", "max_width = 80\n")
        code, output = self.run_check()
        self.assertFails(output, "FAIL vendor/up-v1/src/lib.rs (edition 2018): not formatted",
                         "FAIL vendor/up-v1/src/extra.rs: skipped: not visited and not listed")
        self.repo.write(crf.VENDORED_LIST, "vendor/up-v1/ orch-test-3 vendored upstream crate, kept byte-identical\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("1 roots (0 listing-limit), 2 visited files, 0 more from stdin (0 listed), 1 vendored directories (2 files)", output)

    def test_vendored_path_dependency_is_excluded(self) -> None:
        self.repo.write(
            "Cargo.toml",
            '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2021"\n\n'
            '[dependencies]\nup = { path = "vendor/up-v1" }\n\n[workspace]\n',
        )
        self.repo.write("vendor/up-v1/Cargo.toml", '[package]\nname = "up"\nversion = "1.0.0"\nedition = "2018"\n')
        self.repo.write("vendor/up-v1/src/lib.rs", UNFORMATTED)
        self.repo.write(crf.VENDORED_LIST, "vendor/up-v1/ orch-test-3 vendored upstream crate, kept byte-identical\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("1 roots (0 listing-limit), 2 visited files", output)

    def test_vendored_list_entries(self) -> None:
        self.repo.write("vendor/up-v1/src/lib.rs", CLEAN_INNER)
        self.repo.write("src/x/lib.rs", CLEAN_INNER)
        for text, needle in (
            ("vendor/ orch-test-3 everything\n", "may only list vendor/<crate>/ directories"),
            ("vendor/up-v1 orch-test-3 no slash\n", "may only list vendor/<crate>/ directories"),
            ("vendor/up-v1/src/ orch-test-3 too deep\n", "may only list vendor/<crate>/ directories"),
            ("src/x/ orch-test-3 not vendor\n", "may only list vendor/<crate>/ directories"),
            ("vendor/../ orch-test-3 parent\n", "may only list vendor/<crate>/ directories"),
            ("vendor/*/ orch-test-3 pattern\n", "patterns are not allowed"),
            ("vendor/gone-v1/ orch-test-3 gone\n", "no tracked Rust files: remove its line"),
            ("vendor/up-v1/ orch-test-3\n", "expected 3 fields"),
        ):
            with self.subTest(text=text):
                self.repo.write(crf.VENDORED_LIST, text)
                code, output = self.run_check()
                self.assertFails(output, needle)
        self.repo.write(crf.VENDORED_LIST, "vendor/up-v1/ orch-test-3 vendored upstream crate, kept byte-identical\n")
        self.repo.write(crf.NOT_VISITED_LIST, "vendor/up-v1/src/lib.rs T-1 vendored\n")
        code, output = self.run_check()
        self.assertFails(output, f"listed in {crf.NOT_VISITED_LIST} but under a vendored directory")

    def test_vendored_list_is_required(self) -> None:
        (self.repo.root / crf.VENDORED_LIST).unlink()
        subprocess.run(["git", "rm", "-q", "--cached", crf.VENDORED_LIST], cwd=self.repo.root, check=True)
        code, output = self.run_check()
        self.assertFails(output, f"FAIL {crf.VENDORED_LIST}: missing")


    def write_skipped_module(self, declaration: str) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + declaration)
        self.repo.write("src/gen/mod.rs", "mod part;\n" + UNFORMATTED)
        self.repo.write("src/gen/part.rs", UNFORMATTED)

    def test_skipped_module_directory_line(self) -> None:
        self.write_skipped_module("\n#[rustfmt::skip]\nmod gen;\n")
        code, output = self.run_check()
        self.assertFails(output, "FAIL src/gen/mod.rs: skipped: not visited and not listed")
        self.repo.write(crf.NOT_VISITED_LIST, "src/gen/ orch-test-9 #[rustfmt::skip] mod gen; generated\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.assertIn("1 listed as not visited (1 directories, 2 files), 0 failures", output)

    def test_skipped_module_declared_in_the_parent_module_file(self) -> None:
        self.repo.write("src/lib.rs", CLEAN_LIB + "\nmod outer;\n")
        self.repo.write("src/outer.rs", "#[rustfmt::skip]\nmod gen;\n")
        self.repo.write("src/outer/gen/mod.rs", UNFORMATTED)
        self.repo.write(crf.NOT_VISITED_LIST, "src/outer/gen/ orch-test-9 #[rustfmt::skip] mod gen; in outer.rs\n")
        code, output = self.run_check()
        self.assertEqual(code, 0, output)
        self.repo.write("src/outer.rs", "mod gen;\n")
        code, output = self.run_check()
        self.assertFails(output, "but no .rs file in src/outer/ declares `mod gen;` directly under #[rustfmt::skip]")

    def test_skipped_module_directory_line_needs_the_skip_on_that_mod(self) -> None:
        self.repo.write(crf.NOT_VISITED_LIST, "src/gen/ orch-test-9 #[rustfmt::skip] mod gen; generated\n")
        for declaration, needle in (
            # The skip moved onto a module inserted above (a9d80bd1's shape).
            ("\n#[rustfmt::skip]\nmod other;\nmod gen;\n",
             "but no .rs file in src/ declares `mod gen;` directly under #[rustfmt::skip]"),
            ("\nmod gen;\n", "but no .rs file in src/ declares `mod gen;` directly under #[rustfmt::skip]"),
            ("\n#[rustfmt::skip]\npub(crate) mod gen;\n#[cfg(test)]\nmod gen;\n",
             "but a .rs file in src/ declares `mod gen;` without #[rustfmt::skip] directly above it"),
        ):
            with self.subTest(declaration=declaration):
                self.write_skipped_module(declaration)
                if "mod other;" in declaration:
                    self.repo.write("src/other.rs", CLEAN_INNER)
                code, output = self.run_check()
                self.assertEqual(code, 1)
                self.assertFails(output, needle)

    def test_skipped_module_directory_line_entries(self) -> None:
        self.write_skipped_module("\n#[rustfmt::skip]\nmod gen;\n")
        for text, needle in (
            ("src/gen/ orch-test-9 dir\nsrc/gen/part.rs T-1 file\n",
             f"FAIL src/gen/part.rs: listed in {crf.NOT_VISITED_LIST} but under a directory line"),
            ("src/none/ orch-test-9 none\n", "holds no tracked .rs file"),
            ("src/ orch-test-9 all\n", "but visited (2 files, first src/inner.rs)"),
        ):
            with self.subTest(text=text):
                self.repo.write(crf.NOT_VISITED_LIST, text)
                code, output = self.run_check()
                self.assertFails(output, needle)
        self.repo.write(crf.NOT_VISITED_LIST, "src/gen/ orch-test-9 dir\n")
        self.repo.write(crf.STDIN_LIST, "src/gen/part.rs 2021 orch-test-5 under the directory\n")
        code, output = self.run_check()
        self.assertFails(output, f"listed in {crf.STDIN_LIST} but under a directory line")

    def test_wrong_rustfmt_version_fails(self) -> None:
        code, output = self.run_check(None, "--expected-rustfmt", "rustfmt 9.9.9-stable")
        self.assertEqual(code, 1)
        self.assertIn("rust-format: FAIL: rustfmt is", output)


class FakeRustfmt(Base):
    def test_signals_fail(self) -> None:
        for mode, needle in (
            ("abort-listing", "listing: killed by signal SIGABRT"),
            ("kill-listing", "listing: killed by signal SIGKILL"),
            ("abort-check", "killed by signal SIGABRT"),
            ("kill-check", "killed by signal SIGKILL"),
        ):
            with self.subTest(mode=mode):
                code, output = self.run_check(self.fake_bin(mode))
                self.assertEqual(code, 1, output)
                self.assertFails(output, needle)

    def test_listing_limit_root_checks_its_package_files(self) -> None:
        self.repo.write("src/inner.rs", "pub fn one() {} // FAKE_UNFORMATTED\n")
        self.repo.write("src/extra.rs", CLEAN_INNER)
        self.repo.write("src/known_gap.rs", "// FAKE_UNFORMATTED\n")
        self.repo.write(crf.LISTING_LIMIT_LIST, "src/lib.rs orch-test-2 rustfmt aborts on a module\n")
        self.repo.write(crf.NOT_VISITED_LIST, "src/known_gap.rs orch-test-1 rustfmt aborts on it\n")
        fake = self.fake_bin("abort-listing")
        code, output = self.run_check(fake)
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/inner.rs (edition 2021): not formatted")
        self.assertNotIn("listing: killed", output)
        self.assertNotIn("known_gap", output)
        self.assertNotIn("extra.rs", output)
        self.repo.write("src/inner.rs", CLEAN_INNER)
        code, output = self.run_check(fake)
        self.assertEqual(code, 0, output)
        self.assertIn("1 roots (1 listing-limit), 0 visited files, 3 more from stdin (0 listed)", output)
        # Without the listing-limit line, the abort fails the check.
        self.repo.write(crf.LISTING_LIMIT_LIST, "# root ruling reason\n")
        code, output = self.run_check(fake)
        self.assertFails(output, "listing: killed by signal SIGABRT")

    def test_listing_limit_file_that_opts_out_of_formatting_fails(self) -> None:
        self.repo.write(crf.LISTING_LIMIT_LIST, "src/lib.rs orch-test-2 rustfmt aborts on a module\n")
        fake = self.fake_bin("ignore-probe")
        (fake / "rustfmt").write_text(
            (fake / "rustfmt").read_text(encoding="utf-8").replace(
                'if MODE == "abort-listing":', 'if MODE in ("abort-listing", "ignore-probe"):'),
            encoding="utf-8",
        )
        code, output = self.run_check(fake)
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/inner.rs (edition 2021): rustfmt did not format a probe item")

    def test_omitted_module_is_skipped(self) -> None:
        code, output = self.run_check(self.fake_bin("omit-module"))
        self.assertEqual(code, 1)
        self.assertFails(output, "FAIL src/inner.rs: skipped: not visited and not listed")

    def test_fake_that_echoes_input_passes(self) -> None:
        code, output = self.run_check(self.fake_bin("echo"))
        self.assertEqual(code, 0, output)

    def test_a_file_that_takes_longer_than_a_memory_check_passes(self) -> None:
        self.assertLess(crf.MEMORY_POLL_SECONDS, 0.5)
        code, output = self.run_check(self.fake_bin("slow"))
        self.assertEqual(code, 0, output)

    def test_timeout_fails(self) -> None:
        code, output = self.run_check(self.fake_bin("sleep"), "--wall-seconds", "2")
        self.assertEqual(code, 1)
        self.assertFails(output, "listing: timed out after 2 s")

    def test_memory_limit_fails(self) -> None:
        code, output = self.run_check(self.fake_bin("memory"), "--memory-limit", str(512 * 1024 * 1024))
        self.assertEqual(code, 1)
        cause = "rustfmt exited 1" if crf.KERNEL_MEMORY_LIMIT else "used over 536870912 bytes of memory"
        self.assertFails(output, f"src/lib.rs (edition 2021): {cause}")

    def test_abort_writes_no_core_file(self) -> None:
        workdir = self.repo.root / "src"
        before = set(os.listdir(workdir))
        code, output = self.run_check(self.fake_bin("abort-check"))
        self.assertEqual(code, 1)
        new = set(os.listdir(workdir)) - before
        self.assertEqual({name for name in new if name.startswith("core")}, set())
        root_new = {name for name in os.listdir(self.repo.root) if name.startswith("core")}
        self.assertEqual(root_new, set())


if __name__ == "__main__":
    unittest.main()
