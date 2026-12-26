"""Tests for tools/ci/pr_scope.py and for the workflow steps that obey it."""

from __future__ import annotations

import contextlib
import io
import os
import posixpath
import re
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.ci import pr_scope

ROOT = Path(__file__).resolve().parents[2]
JOBS = ("rust-parity", "windows-msvc", "cli-template")
CONDITION = "steps.scope.outputs.scope != 'skip'"

PLAIN = "pub fn width() -> f32 { 1.0 }\n"
WINDOWS = "#[cfg(windows)]\nfn width() {}\n"

# Changed paths, and whether rust-parity, and windows-msvc with cli-template,
# run in full. A path's content is PLAIN unless CONTENTS says otherwise.
TABLE = [
    ("documentation", ["docs/CI.md", "docs/progress/a/b.md", "README.md"], False, False),
    ("a generated file in docs", ["docs/v02/generated/div-ffi-symbols.txt"], True, False),
    ("a template's Markdown", ["crates/div-cli/templates/default/README.md"], True, True),
    ("Markdown beside code", ["crates/div-layout/THIRD_PARTY.md"], True, False),
    ("shared Rust", ["crates/div-layout/src/grid.rs"], True, False),
    ("shared Rust and documentation", ["docs/CI.md", "crates/div-layout/src/grid.rs"], True, False),
    ("a fixture", ["tests/fidelity/fixtures/calc-v1/chromium-linux.json"], True, False),
    ("a Python tool", ["tools/style/generate_properties.py"], True, False),
    ("a Windows fixture", ["tests/fidelity/fixtures/calc-v1/chromium-windows.json"], True, True),
    ("the platform crate", ["crates/div-platform/src/lib.rs"], True, True),
    ("Rust with a Windows condition", ["crates/divui/src/window.rs"], True, True),
    ("a Windows condition that goes", ["crates/divui/src/gone.rs"], True, True),
    ("a deleted file with one", ["crates/divui/src/deleted.rs"], True, True),
    ("one platform file among many", ["docs/CI.md", "crates/div-svg/src/a.rs", "Cargo.lock"], True, True),
    ("the CLI", ["crates/div-cli/src/new.rs"], True, True),
    ("what checks the templates", ["tools/framework/check_cli_template.py"], True, True),
    ("a workflow", [".github/workflows/ci.yml"], True, True),
    ("an action", [".github/actions/pr-scope/action.yml"], True, True),
    ("a CI tool", ["tools/ci/pr_scope.py"], True, True),
    ("the prebuilt Skia tool", ["tools/skia_prebuilt.py"], True, True),
    ("the lockfile", ["Cargo.lock"], True, True),
    ("another lockfile", ["fuzz/Cargo.lock"], True, False),
    ("a manifest", ["crates/div-layout/Cargo.toml"], True, True),
    ("a build script", ["crates/div-ffi/build.rs"], True, True),
    ("vendored code", ["vendor/skrifa-v0_40/src/lib.rs"], True, True),
    ("the UI Automation script", ["tools/platform/verify_windows_uia.ps1"], True, True),
    ("nothing at all", [], True, True),
]
CONTENTS = {
    "crates/divui/src/window.rs": (WINDOWS, WINDOWS),
    "crates/divui/src/gone.rs": (WINDOWS, PLAIN),
    "crates/divui/src/deleted.rs": (WINDOWS, None),
}


def contents(path: str) -> tuple[str | None, str | None]:
    return CONTENTS.get(path, (PLAIN, PLAIN))


class DecisionTest(unittest.TestCase):
    def test_the_table_of_changed_paths(self) -> None:
        for case, files, rust_parity, windows in TABLE:
            for job, expected in zip(JOBS, (rust_parity, windows, windows)):
                with self.subTest(case, job=job):
                    decision = pr_scope.decide(job, files, contents)
                    self.assertEqual(decision.full, expected, decision.reason)
                    self.assertTrue(decision.reason)

    def test_each_form_of_a_windows_condition(self) -> None:
        for text in (
            "#[cfg(windows)]",
            "#![cfg(any(target_os = \"linux\", windows))]",
            "#[cfg(any(\n    unix,\n    windows,\n))]",
            "#[cfg(not(windows))]",
            "#[cfg_attr(windows, ignore)]",
            "if cfg!(windows) { 38 } else { 39 }",
            "    all(feature = \"windows\", target_os = \"windows\")",
            "#[cfg(target_env = \"msvc\")]",
        ):
            with self.subTest(text):
                self.assertTrue(pr_scope.WINDOWS_CONDITION.search(text))
        for text in (
            "let windows = document.windows();",
            "#[cfg(test)]\nmod windows_of_text;",
            "#[cfg(target_os = \"linux\")]\nfn a(windows: usize) {}",
            "for pair in items.windows(2) {",
        ):
            with self.subTest(text):
                self.assertIsNone(pr_scope.WINDOWS_CONDITION.search(text))

    def test_every_listed_path_exists(self) -> None:
        for name in (*pr_scope.PLATFORM_DIRECTORIES, *pr_scope.PLATFORM_FILES):
            with self.subTest(name):
                self.assertTrue((ROOT / name).exists())


class PullRequestTest(unittest.TestCase):
    """The tool as the action runs it: in a checkout of depth 1, after its fetch."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(temporary.cleanup)
        self.tmp = Path(temporary.name)
        self.origin = self.tmp / "origin"
        self.origin.mkdir()
        self.git(self.origin, "init", "--quiet", "--initial-branch=main")
        self.git(self.origin, "config", "uploadpack.allowAnySHA1InWant", "true")
        self.commit({"docs/a.md": "a", "crates/x/src/lib.rs": PLAIN, "crates/x/src/w.rs": WINDOWS}, "base")

    def git(self, directory: Path, *arguments: str) -> str:
        identity = ("-c", "user.name=test", "-c", "user.email=test@localhost", "-c", "core.autocrlf=false")
        result = subprocess.run(["git", *identity, *arguments], cwd=directory, check=True, capture_output=True, text=True)
        return result.stdout.strip()

    def commit(self, files: dict[str, str | None], message: str) -> None:
        for name, text in files.items():
            path = self.origin / name
            if text is None:
                path.unlink()
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
        self.git(self.origin, "add", "--all")
        self.git(self.origin, "commit", "--quiet", "--message", message)

    def pull_request(self, files: dict[str, str | None]) -> Path:
        """A runner's checkout of a pull request that is behind main."""
        self.git(self.origin, "checkout", "--quiet", "-b", "change")
        self.commit(files, "change")
        self.git(self.origin, "checkout", "--quiet", "main")
        self.commit({"Cargo.lock": "someone else's change"}, "main moves on")
        self.git(self.origin, "merge", "--quiet", "--no-ff", "--no-edit", "change")
        checkout = self.tmp / "checkout"
        self.git(self.tmp, "clone", "--quiet", "--depth=1", self.origin.as_uri(), str(checkout))
        self.git(checkout, "fetch", "--no-tags", "--depth=2", "origin", self.git(checkout, "rev-parse", "HEAD"))
        return checkout

    def run_tool(self, checkout: Path, job: str, labels: list[str] | Exception) -> tuple[str, str]:
        output = self.tmp / "output"
        output.write_text("", encoding="utf-8")
        environment = {"GITHUB_OUTPUT": str(output), "GITHUB_STEP_SUMMARY": str(self.tmp / "summary")}
        before = os.getcwd()
        os.chdir(checkout)
        try:
            with (
                mock.patch.dict(os.environ, environment),
                mock.patch.object(pr_scope, "labels", side_effect=[labels]),
                contextlib.redirect_stdout(io.StringIO()) as text,
            ):
                pr_scope.main([job])
        finally:
            os.chdir(before)
            self.answer = output.read_text(encoding="utf-8")
        return text.getvalue(), self.answer

    def test_shared_code_leaves_the_windows_jobs_to_the_queue(self) -> None:
        checkout = self.pull_request({"crates/x/src/lib.rs": PLAIN * 2})
        text, answer = self.run_tool(checkout, "windows-msvc", [])
        # Cargo.lock changed on main, not in the pull request.
        self.assertEqual(answer, "scope=skip\n")
        self.assertIn("none of the 1 changed files", text)
        self.assertIn("The merge queue runs it in full", text)
        self.assertIn("none of the 1 changed files", (self.tmp / "summary").read_text(encoding="utf-8"))
        self.assertEqual(self.run_tool(checkout, "rust-parity", [])[1], "scope=full\n")

    def test_a_windows_condition_is_found_on_either_side(self) -> None:
        checkout = self.pull_request({"crates/x/src/w.rs": None})
        text, answer = self.run_tool(checkout, "cli-template", [])
        self.assertEqual(answer, "scope=full\n")
        self.assertIn("crates/x/src/w.rs has code for Windows", text)

    def test_the_label_asks_for_every_job(self) -> None:
        checkout = self.pull_request({"docs/a.md": "b"})
        for job in JOBS:
            with self.subTest(job):
                self.assertEqual(self.run_tool(checkout, job, ["bug"])[1], "scope=skip\n")
                text, answer = self.run_tool(checkout, job, ["bug", "full-ci"])
                self.assertEqual(answer, "scope=full\n")
                self.assertIn("has the label full-ci", text)

    def test_a_failure_gives_no_answer(self) -> None:
        checkout = self.pull_request({"docs/a.md": "b"})
        with self.assertRaises(OSError):
            self.run_tool(checkout, "rust-parity", OSError("no network"))
        self.assertEqual(self.answer, "")
        # A commit that is not a merge: there is no base to compare with.
        self.git(checkout, "checkout", "--quiet", "HEAD^1")
        with self.assertRaisesRegex(SystemExit, "not a pull request's merge commit"):
            self.run_tool(checkout, "rust-parity", [])
        self.assertEqual(self.answer, "")


def job_steps(workflow: str, job: str) -> list[str]:
    """The text of each step of a job."""
    body = re.search(rf"^  {job}:\n(.*?)(?=^  [a-z-]+:\n|\Z)", workflow, re.M | re.S).group(1)
    return re.split(r"^(?=      - )", body.split("\n    steps:\n", 1)[1], flags=re.M)[1:]


def workflow_mistakes(workflow: str) -> list[str]:
    """Where a job's steps would not follow the decision, or not fail towards a full run."""
    mistakes = []
    for job in JOBS:
        steps = job_steps(workflow, job)
        deciding = [index for index, step in enumerate(steps) if "./.github/actions/pr-scope" in step]
        if len(deciding) != 1:
            mistakes.append(f"{job}: {len(deciding)} decision steps")
            continue
        decision = steps[deciding[0]]
        for line in ("id: scope", "if: github.event_name == 'pull_request'", "continue-on-error: true", f"  job: {job}"):
            if f"        {line}\n" not in decision:
                mistakes.append(f"{job}: the decision step lacks `{line}`")
        for step in steps[deciding[0] + 1 :]:
            name = step.splitlines()[0].strip()
            conditions = re.findall(r"^(?:      - |        )if: (.*)$", step, re.M)
            if len(conditions) != 1 or CONDITION not in conditions[0].split(" && ") or "||" in conditions[0]:
                mistakes.append(f"{job}: {name} does not follow the decision")
    return mistakes


class WorkflowTest(unittest.TestCase):
    def setUp(self) -> None:
        self.workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")

    def test_the_workflow_follows_the_decision(self) -> None:
        self.assertEqual(workflow_mistakes(self.workflow), [])
        for job in JOBS:
            self.assertGreater(len(job_steps(self.workflow, job)), 8)

    def test_a_forgotten_condition_or_an_unsafe_decision_is_a_mistake(self) -> None:
        for old, new, mistake in (
            (f"        if: {CONDITION}\n        run: $SKIA_CARGO build --workspace", "        run: $SKIA_CARGO build --workspace", "Build the headless workspace does not follow"),
            (f"if: always() && {CONDITION}", f"if: always() || {CONDITION}", "does not follow"),
            ("        continue-on-error: true\n", "", "lacks `continue-on-error: true`"),
            ("        if: github.event_name == 'pull_request'\n        continue", "        continue", "lacks `if: github.event_name"),
            ("          job: windows-msvc\n", "          job: rust-parity\n", "windows-msvc: the decision step lacks `  job: windows-msvc`"),
        ):
            with self.subTest(mistake):
                self.assertIn(old, self.workflow)
                self.assertIn(mistake, "; ".join(workflow_mistakes(self.workflow.replace(old, new))))

    def test_no_job_itself_is_conditional(self) -> None:
        # GitHub counts a skipped required check as passed, so a job must run
        # and say why it does nothing.
        jobs = self.workflow.split("\njobs:\n", 1)[1]
        self.assertIsNone(re.search(r"^    (?:if|needs|continue-on-error):", jobs, re.M))


OTHER_DOCS = re.compile(r"(?:\w[\w.-]*/)+docs/")


def documentation_reads(rust: str, documentation: set[str], source: str = "", others: frozenset[str] = frozenset()) -> list[str]:
    """String literals in Rust source that name a documentation file.

    `docs/` below another named folder, such as a path in Skia's source, is
    not this repository's `docs/`. Nor is a path that leads from the folder of
    `source` to one of the `others`, for example to a crate's own README.md.
    """
    found = []
    for text in re.findall(r'"([^"\\\n]*)"', rust):
        path = re.sub(r"^(?:\.{0,2}/)+", "", text)
        if text.startswith("../") and posixpath.normpath(posixpath.join(posixpath.dirname(source), text)) in others:
            continue
        if path in documentation or ("docs/" in path and not OTHER_DOCS.match(path)):
            found.append(text)
    return found


class DocumentationTest(unittest.TestCase):
    def test_no_rust_source_reads_a_file_that_counts_as_documentation(self) -> None:
        tracked = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True).stdout
        files = [name for name in tracked.decode("utf-8").split("\0") if name and not name.startswith("vendor/")]
        documentation = {name for name in files if pr_scope.DOCUMENTATION.fullmatch(name)}
        self.assertIn("docs/CI.md", documentation)
        sources = [name for name in files if name.endswith(".rs")]
        self.assertGreater(len(sources), 500)
        others = frozenset(files) - documentation
        for name in sources:
            text = (ROOT / name).read_text(encoding="utf-8")
            self.assertEqual(documentation_reads(text, documentation, name, others), [], name)

    def test_a_source_that_reads_one_is_found(self) -> None:
        for text in ('include_str!("../../../docs/CI.md")', 'include_str!("../../../README.md")', 'join("docs/v02")'):
            with self.subTest(text):
                self.assertEqual(len(documentation_reads(text, {"README.md", "docs/CI.md"})), 1)
        for text in ('format!("{root}/docs/CI.md")', 'join("crates/../docs/v02")', 'join("/../../docs/v02")'):
            with self.subTest(text):
                self.assertEqual(len(documentation_reads(text, {"docs/CI.md"})), 1)

    def test_the_docs_folder_of_another_tree_is_not_ours(self) -> None:
        self.assertEqual(documentation_reads('"third_party/externals/freetype/docs/FTL.TXT"', {"docs/CI.md"}), [])

    def test_a_crates_own_readme_is_not_the_repositorys(self) -> None:
        reads = lambda source: documentation_reads(
            'include_str!("../README.md")', {"README.md"}, source, frozenset({"crates/one/README.md"}))
        self.assertEqual(reads("crates/one/tests/readme.rs"), [])
        self.assertEqual(reads("tools/readme.rs"), ["../README.md"])
        self.assertEqual(reads("crates/one/src/deep/readme.rs"), ["../README.md"])
        self.assertEqual(documentation_reads('["*.md", "assets/README.md"]', {"README.md"}), [])


if __name__ == "__main__":
    unittest.main()
