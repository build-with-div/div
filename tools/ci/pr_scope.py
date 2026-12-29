#!/usr/bin/env python3
"""Decide whether a pull request's own run needs one of the heavy CI jobs.

    python tools/ci/pr_scope.py windows-msvc

The merge queue, `main` and the weekly run always run every job in full, so
nothing reaches `main` without them, and the workflow asks this tool only for
`pull_request` events. There it saves the jobs that the change is unlikely to
break:

- `rust-parity` is needed unless the change touches documentation only.
- `windows-msvc` and `cli-template` are needed if the change touches platform
  code, CI, the CLI or its templates, dependencies or build scripts.
- The label `full-ci` asks for every job. It is read when the job runs, so
  after adding it, re-run the job.

The answer goes to GITHUB_OUTPUT as `scope=full` or `scope=skip`, and the
reason to the log and the run's summary. Anything unexpected is an error with
no answer, and the workflow runs a job in full unless the answer is `skip`.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from collections.abc import Callable
from dataclasses import dataclass

LABEL = "full-ci"

# Markdown that no Rust build or test reads (test_pr_scope.py checks that).
DOCUMENTATION = re.compile(r"docs/.+\.md|[^/]+\.md")

PLATFORM_DIRECTORIES = (
    ".cargo/",
    ".github/",
    "crates/div-cli/",
    "crates/div-platform/",
    "tools/ci/",
    "tools/framework/",  # What cli-template runs.
    "tools/platform/",  # What windows-msvc drives the examples with.
    "vendor/",
)
PLATFORM_FILES = ("Cargo.lock", "skia-archives.lock", "tools/ffi/verify_native_window.py", "tools/skia_prebuilt.py")
PLATFORM_NAMES = ("Cargo.toml", "build.rs")
# Rust that is not the same program on Windows: cfg(windows), cfg!(not(windows)),
# cfg(target_os = "windows"), feature = "windows".
WINDOWS_CONDITION = re.compile(
    r"\bcfg(?:_attr)?!?\s*\([^\]{;]*\bwindows\b"
    r'|\b(?:target_os|target_family|feature)\s*=\s*"windows"'
    r'|\btarget_env\s*=\s*"msvc"'
)

# A file's content on both sides of the change; None where it does not exist.
Contents = Callable[[str], tuple["str | None", "str | None"]]


@dataclass(frozen=True)
class Decision:
    full: bool
    reason: str


def platform_reason(path: str, contents: Contents) -> str | None:
    """Why a changed file needs the Windows and template jobs, or None."""
    if path.startswith(PLATFORM_DIRECTORIES) or path in PLATFORM_FILES or path.rsplit("/", 1)[-1] in PLATFORM_NAMES:
        return f"{path} is platform, CLI, CI or dependency code"
    if "windows" in path.lower() or "win32" in path.lower():
        return f"{path} is for Windows only"
    if path.endswith(".rs") and any(text and WINDOWS_CONDITION.search(text) for text in contents(path)):
        return f"{path} has code for Windows"
    return None


def decide(job: str, files: list[str], contents: Contents) -> Decision:
    """What the changed files alone say about a job."""
    if not files:
        return Decision(True, "the pull request changes no file, which is unexpected")
    if all(DOCUMENTATION.fullmatch(path) for path in files):
        return Decision(False, f"the pull request changes documentation only ({len(files)} files)")
    if job == "rust-parity":
        return Decision(True, "the pull request changes more than documentation")
    for path in files:
        reason = platform_reason(path, contents)
        if reason:
            return Decision(True, reason)
    return Decision(
        False,
        f"none of the {len(files)} changed files is platform code, CI, the CLI, a template or a dependency",
    )


def output_of(*command: str) -> str:
    result = subprocess.run(command, stdout=subprocess.PIPE, check=True)
    return result.stdout.decode("utf-8")


def changed_files() -> list[str]:
    """The pull request's files: GitHub's merge commit against its first parent."""
    parents = output_of("git", "rev-list", "--parents", "--max-count=1", "HEAD").split()[1:]
    if len(parents) != 2:
        raise SystemExit(f"pr_scope: HEAD has {len(parents)} parents; it is not a pull request's merge commit")
    names = output_of("git", "diff", "--name-only", "--no-renames", "-z", "HEAD^1", "HEAD")
    return [name for name in names.split("\0") if name]


def committed_contents(path: str) -> tuple[str | None, str | None]:
    def at(revision: str) -> str | None:
        if not output_of("git", "ls-tree", "--name-only", revision, "--", path):
            return None
        shown = subprocess.run(["git", "show", f"{revision}:{path}"], stdout=subprocess.PIPE, check=True)
        return shown.stdout.decode("utf-8", errors="replace")

    return at("HEAD^1"), at("HEAD")


def labels() -> list[str]:
    """The labels as they are now, not as they were when the run was triggered."""
    pull_request = f"repos/{os.environ['GITHUB_REPOSITORY']}/pulls/{int(os.environ['PR_NUMBER'])}"
    return json.loads(output_of("gh", "api", pull_request, "--jq", "[.labels[].name]"))


def publish(job: str, decision: Decision) -> None:
    """Tell the reader why, and only then the workflow what."""
    if decision.full:
        text = f"{job} runs in full: {decision.reason}."
        print(text)
    else:
        text = (
            f"{job} did not run here: {decision.reason}. The merge queue runs it in full before anything reaches "
            f"main. To run it now, add the label {LABEL} and re-run the job."
        )
        print(f"::notice title={job} is left to the merge queue::{text}")
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8", newline="\n") as summary:
            summary.write(f"{text}\n")
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8", newline="\n") as output:
            output.write(f"scope={'full' if decision.full else 'skip'}\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("job", choices=("rust-parity", "windows-msvc", "cli-template"))
    args = parser.parse_args(argv)
    decision = decide(args.job, changed_files(), committed_contents)
    if not decision.full and LABEL in labels():
        decision = Decision(True, f"the pull request has the label {LABEL}")
    publish(args.job, decision)
    return 0


if __name__ == "__main__":
    sys.exit(main())
