#!/usr/bin/env python3
"""Check that every Rust file in the repository is formatted, and that none is skipped.

`cargo fmt --all --check` can pass when rustfmt crashes. This check replaces it:

1. It finds every target root (lib, bin, test, example, bench, build script) of
   the workspace, of each local path dependency and of each other tracked
   Cargo.toml (a separate workspace), with its edition.
2. It copies the tracked .rs files and rustfmt configurations into a new
   directory whose path holds a random part chosen at run time, and runs
   rustfmt -v on each root there. rustfmt prints resolved paths, so only
   "Formatting <that directory>/..." lines count as visited files, and no
   line of committed source can add one. The copies are separate files:
   nothing rustfmt does there can reach the repository.
3. It formats each visited file once per edition from stdin, with the
   repository's root rustfmt.toml passed by --config-path (it must be tracked,
   so no configuration above the checkout or in the home directory applies),
   and requires rustfmt's output to equal the file byte for byte, with exit
   status 0 and nothing on stderr. A nested rustfmt configuration with a
   visited file under it fails the check, and so does a root configuration
   that turns on wrap_comments or normalize_comments.
4. Every tracked .rs file must be visited, or listed in the not-visited list
   with a reason and a ruling. A directory line there (`a/b/x/`) covers the
   files of a module rustfmt is told to skip: it holds only while a .rs file
   in `a/b/` declares `mod x;` directly under `#[rustfmt::skip]`, and no file
   there declares it without. A file rustfmt cannot reach from a root (a
   module declared by a macro, a file brought in by include!, a standalone
   file) may instead be on the stdin list, with its edition, a ruling and a
   reason: it is checked from stdin like a visited file. When a root visits
   it, its line must go.
   A file checked from stdin has no listing to show that rustfmt formats it,
   so it is checked again with a badly formatted probe item appended: rustfmt
   must reformat the probe, which an inner `#![rustfmt::skip]` (in any form)
   would stop.
   A vendored upstream crate keeps its upstream formatting and is not
   formatted: a `vendor/<crate>/` line on the vendored list, with a ruling and
   a reason, excludes that directory and nothing else. Nothing here checks
   what the vendored files hold.
5. A root on the listing-limit list (with a reason and a ruling) is one whose
   listing rustfmt cannot complete. Its listing must still fail; instead of
   it, every tracked .rs file under its package directory that no other root
   visits and that is not on the not-visited list is checked from stdin with
   the root's edition. When the listing succeeds again, the root's line must
   go, so the list only shrinks.
6. Files listed in the baseline (frozen or awaiting replacement) must still be
   badly formatted and unchanged. The baseline may only shrink.
7. Every line of every list cites a ruling: an id on the rulings list. With
   --base-ref the rulings list is read from the base commit as well, and a
   ruling must be on both, so a pull request cannot grant itself a ruling: a
   new ruling lands on its own first.
8. With --base-ref, the lists are compared with the base commit's: a new
   baseline or listing-limit line fails, a baseline line kept from the base
   must equal the base's line, and a new line on the not-visited, stdin or
   vendored list is printed as a note for review.

It never prints or saves file contents, diffs or rustfmt's own output: only
paths, editions, causes and counts.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import resource
import secrets
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath

EXPECTED_RUSTFMT = "rustfmt 1.8.0-stable"
EXPECTED_CARGO = "cargo 1.94.1"
NOT_VISITED_LIST = "tools/ci/rust-format-not-visited.txt"
LISTING_LIMIT_LIST = "tools/ci/rust-format-listing-limit.txt"
STDIN_LIST = "tools/ci/rust-format-stdin.txt"
VENDORED_LIST = "tools/ci/rust-format-vendored.txt"
EDITIONS = ("2015", "2018", "2021", "2024")
BASELINE = "tools/ci/rust-format-baseline.txt"
RULINGS_LIST = "tools/ci/rust-format-rulings.txt"
BASELINE_GROUPS = ("frozen-R7", "replacement")
MEMORY_LIMIT = 4 * 1024 * 1024 * 1024
CPU_SECONDS = 60
WALL_SECONDS = 90
# macOS refuses RLIMIT_AS, RLIMIT_DATA and RLIMIT_RSS below what every process
# maps at its start, so `run_tool` measures the memory in use there and stops
# a tool that goes over the limit itself.
KERNEL_MEMORY_LIMIT = sys.platform != "darwin"
MEMORY_POLL_SECONDS = 0.2
PATTERN_CHARACTERS = set("*?[]{}!")
ROOT_CONFIG = "rustfmt.toml"
COMMENT_OPTIONS = re.compile(r"^\s*(wrap_comments|normalize_comments)\s*=\s*true\b", re.M)
# Appended to a file checked from stdin: rustfmt must reformat it.
PROBE = b"\n\nfn  rust_format_probe ( ) { }\n"
PROBE_FORMATTED = b"fn rust_format_probe() {}"


class CheckError(Exception):
    """A failure that stops the check before it can report per-file results."""


@dataclass
class Limits:
    memory: int = MEMORY_LIMIT
    cpu: int = CPU_SECONDS
    wall: int = WALL_SECONDS


@dataclass
class Run:
    returncode: int | None
    stdout: bytes
    stderr: bytes
    cause: str | None = None

    @property
    def stderr_bytes(self) -> int:
        return len(self.stderr)

    @property
    def ok(self) -> bool:
        return self.cause is None and self.returncode == 0


@dataclass
class Root:
    path: str  # repository-relative POSIX path
    edition: str
    package: str
    kind: str
    package_dir: str = ""  # repository-relative directory of the package's manifest


@dataclass
class Report:
    failures: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)

    def fail(self, path: str, edition: str | None, cause: str) -> None:
        where = f"{path} (edition {edition})" if edition else path
        self.failures.append(f"FAIL {where}: {cause}")


def limited(limits: Limits):
    def apply() -> None:
        os.setsid()
        if KERNEL_MEMORY_LIMIT:
            resource.setrlimit(resource.RLIMIT_AS, (limits.memory, limits.memory))
        # SIGXCPU at the soft limit, SIGKILL one second later.
        resource.setrlimit(resource.RLIMIT_CPU, (limits.cpu, limits.cpu + 1))
        # 1 byte: no core file, and no pipe handler either.
        resource.setrlimit(resource.RLIMIT_CORE, (1, 1))

    return apply


def resident_memory(group: int) -> int:
    """The memory in use by a process group, in bytes."""
    listing = subprocess.run(["/bin/ps", "-Ao", "pgid=,rss="], capture_output=True, text=True, check=True)
    rows = (line.split() for line in listing.stdout.splitlines())
    return sum(int(rss) * 1024 for pgid, rss in rows if int(pgid) == group)


def stop_group(process: subprocess.Popen) -> None:
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        # macOS answers EPERM for a group that has only zombies left.
        pass
    process.communicate()


def run_tool(
    argv: list[str],
    *,
    cwd: Path,
    limits: Limits,
    stdin: bytes | None = None,
    env: dict[str, str] | None = None,
) -> Run:
    """Run a tool under the limits. Its output is returned, never printed."""
    try:
        process = subprocess.Popen(
            argv,
            cwd=cwd,
            stdin=subprocess.PIPE if stdin is not None else subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            preexec_fn=limited(limits),
            env=env,
        )
    except OSError as error:
        return Run(None, b"", b"", f"cannot start {Path(argv[0]).name}: {error.strerror}")
    deadline = time.monotonic() + limits.wall
    while True:
        left = max(deadline - time.monotonic(), 0)
        try:
            # After a timeout the next call goes on where this one stopped. It
            # still has the input, and refuses to be given it again.
            stdout, stderr = process.communicate(
                stdin, timeout=left if KERNEL_MEMORY_LIMIT else min(left, MEMORY_POLL_SECONDS)
            )
            break
        except subprocess.TimeoutExpired:
            stdin = None
            if time.monotonic() >= deadline:
                stop_group(process)
                return Run(None, b"", b"", f"timed out after {limits.wall} s")
            if not KERNEL_MEMORY_LIMIT and resident_memory(process.pid) > limits.memory:
                stop_group(process)
                return Run(None, b"", b"", f"used over {limits.memory} bytes of memory")
    code = process.returncode
    if code < 0:
        try:
            name = signal.Signals(-code).name
        except ValueError:
            name = str(-code)
        cause = f"killed by signal {name}"
        if -code == signal.SIGXCPU:
            cause += f" (over {limits.cpu} s of CPU time)"
        return Run(code, b"", stderr, cause)
    return Run(code, stdout, stderr)


def checked_output(argv: list[str], cwd: Path, env: dict[str, str]) -> bytes:
    result = subprocess.run(argv, cwd=cwd, env=env, capture_output=True)
    if result.returncode != 0:
        raise CheckError(f"{' '.join(argv[:3])} exited {result.returncode}")
    return result.stdout


def tool_env(toolchain_bin: Path) -> dict[str, str]:
    env = dict(os.environ)
    env["PATH"] = os.pathsep.join([str(toolchain_bin), "/usr/bin", "/bin"])
    env["CARGO_NET_OFFLINE"] = "true"
    env.pop("RUSTFMT", None)
    env.pop("RUSTUP_TOOLCHAIN", None)
    return env


def check_tools(toolchain_bin: Path, env: dict[str, str], expected_rustfmt: str, expected_cargo: str) -> tuple[Path, Path]:
    rustfmt = toolchain_bin / "rustfmt"
    cargo = toolchain_bin / "cargo"
    for tool, expected in ((rustfmt, expected_rustfmt), (cargo, expected_cargo)):
        if not tool.is_file() or not os.access(tool, os.X_OK):
            raise CheckError(f"{tool} is missing or not executable")
        version = checked_output([str(tool), "--version"], toolchain_bin, env).decode("utf-8", "replace").strip()
        if not version.startswith(expected + " ") and version != expected:
            raise CheckError(f"{tool.name} is {version!r}, expected {expected!r}")
    return rustfmt, cargo


def repo_relative(path: Path, repo: Path) -> str:
    resolved = path.resolve()
    try:
        return resolved.relative_to(repo).as_posix()
    except ValueError:
        raise CheckError(f"{path} is outside the repository") from None


def find_roots(cargo: Path, repo: Path, env: dict[str, str], manifests: list[str] = ()) -> list[Root]:
    """Target roots of the workspace, of each local path dependency and of
    each of these other manifests that no earlier metadata covered."""
    pending = [repo / "Cargo.toml"]
    others = sorted(manifests, reverse=True)
    seen_manifests: set[Path] = set()
    seen_packages: set[str] = set()
    package_manifests: set[Path] = set()
    roots: list[Root] = []
    while pending or others:
        if not pending:
            other = (repo / others.pop()).resolve()
            if other not in package_manifests:
                pending.append(other)
            continue
        manifest = pending.pop().resolve()
        if manifest in seen_manifests:
            continue
        seen_manifests.add(manifest)
        repo_relative(manifest, repo)
        data = json.loads(
            checked_output(
                [str(cargo), "metadata", "--offline", "--no-deps", "--format-version", "1",
                 "--manifest-path", str(manifest)],
                repo,
                env,
            )
        )
        for package in data["packages"]:
            package_manifests.add(Path(package["manifest_path"]).resolve())
            if package["id"] in seen_packages:
                continue
            seen_packages.add(package["id"])
            package_dir = repo_relative(Path(package["manifest_path"]).parent, repo)
            for target in package["targets"]:
                roots.append(
                    Root(
                        repo_relative(Path(target["src_path"]), repo),
                        target["edition"],
                        package["name"],
                        "/".join(target["kind"]),
                        package_dir,
                    )
                )
            for dependency in package["dependencies"]:
                if dependency.get("path"):
                    pending.append(Path(dependency["path"]) / "Cargo.toml")
    if not roots:
        raise CheckError("cargo metadata found no targets")
    return roots


def copy_for_listing(repo: Path, paths: set[str], destination: Path) -> Path:
    """Copy these repository files, as new files, into destination. Return its real path."""
    destination.mkdir()
    for path in sorted(paths):
        target = destination / path
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(repo / path, target)
    return destination.resolve()


def listing_files(tracked: set[str]) -> set[str]:
    return {
        path
        for path in tracked
        if path.endswith(".rs") or PurePosixPath(path).name in ("rustfmt.toml", ".rustfmt.toml")
    }


def list_visited(
    rustfmt: Path, root: Root, copy: Path, limits: Limits, env: dict[str, str], report: Report
) -> set[str] | None:
    """Files rustfmt visits from this root, from its -v lines in the random copy."""
    prefix = str(copy) + "/"
    marker = "Formatting " + prefix
    run = run_tool(
        [str(rustfmt), "-v", "--emit", "stdout", "--edition", root.edition,
         "--config-path", prefix + ROOT_CONFIG, prefix + root.path],
        cwd=copy,
        limits=limits,
        env=env,
    )
    if not run.ok:
        report.fail(root.path, root.edition, f"listing: {run.cause or f'rustfmt exited {run.returncode}'}")
        return None
    visited: set[str] = set()
    # rustfmt's -v lines may go to either stream; only marked lines count.
    for raw in (run.stdout + b"\n" + run.stderr).split(b"\n"):
        line = raw.decode("utf-8", "surrogateescape").rstrip("\r")
        if not line.startswith(marker):
            continue
        # rustfmt prints `#[path = "../x.rs"]` modules unnormalized.
        normalized = os.path.normpath(line[len("Formatting "):])
        if not normalized.startswith(prefix):
            report.fail(root.path, root.edition, "listing: rustfmt named a path outside the copy")
            return None
        visited.add(PurePosixPath(normalized[len(prefix):]).as_posix())
    if root.path not in visited:
        report.fail(root.path, root.edition, "listing: rustfmt did not list the root itself")
        return None
    return visited


def format_stdin(
    rustfmt: Path, data: bytes, edition: str, repo: Path, limits: Limits, env: dict[str, str]
) -> tuple[bytes | None, str | None]:
    """rustfmt's output for data, or None and the cause of the failure."""
    run = run_tool(
        [str(rustfmt), "--emit", "stdout", "--edition", edition, "--config-path", str(repo / ROOT_CONFIG)],
        cwd=repo,
        limits=limits,
        stdin=data,
        env=env,
    )
    if run.cause:
        return None, run.cause
    if run.returncode != 0:
        return None, f"rustfmt exited {run.returncode} (stderr {run.stderr_bytes} bytes, not shown)"
    if run.stderr_bytes:
        return None, f"rustfmt wrote {run.stderr_bytes} bytes to stderr (not shown)"
    if not run.stdout and data:
        return None, "rustfmt returned no output"
    return run.stdout, None


def check_file(
    rustfmt: Path, path: str, edition: str, repo: Path, limits: Limits, env: dict[str, str],
    probe: bool = False,
) -> tuple[str, str | None]:
    """Return ("clean" | "unformatted" | "error", cause). With probe, the file
    must also let rustfmt reformat an item appended to it."""
    data = (repo / path).read_bytes()
    output, cause = format_stdin(rustfmt, data, edition, repo, limits, env)
    if output is None:
        return "error", cause
    if probe:
        probed, cause = format_stdin(rustfmt, data + PROBE, edition, repo, limits, env)
        if probed is None:
            return "error", f"probe: {cause}"
        if PROBE_FORMATTED not in probed:
            return "error", "rustfmt did not format a probe item: the file opts out of formatting"
    return ("clean", None) if output == data else ("unformatted", None)


def git_files(repo: Path, *pathspec: str) -> set[str]:
    out = subprocess.run(
        ["git", "-c", "core.quotepath=off", "ls-files", "-z", "--", *pathspec],
        cwd=repo, capture_output=True, check=True,
    ).stdout
    return {name for name in out.decode("utf-8", "surrogateescape").split("\0") if name}


def read_list(text: str, fields: int, name: str, report: Report) -> dict[str, list[str]]:
    entries: dict[str, list[str]] = {}
    for number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        parts = stripped.split(None, fields - 1)
        if len(parts) != fields:
            report.fail(f"{name}:{number}", None, f"expected {fields} fields")
            continue
        path = parts[0]
        if PATTERN_CHARACTERS & set(path):
            report.fail(f"{name}:{number}", None, "patterns are not allowed, list exact paths")
            continue
        if path in entries:
            report.fail(f"{name}:{number}", None, f"{path} is listed twice")
            continue
        entries[path] = parts[1:]
    return entries


def read_repo_list(repo: Path, name: str, fields: int, report: Report) -> dict[str, list[str]]:
    file = repo / name
    if not file.is_file():
        report.fail(name, None, "missing")
        return {}
    return read_list(file.read_text(encoding="utf-8"), fields, name, report)


def read_path_list(file: Path | None) -> set[str] | None:
    if file is None or not file.is_file():
        return None
    return {
        line.strip()
        for line in file.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    }


def skip_declarations(repo: Path, directory: str, tracked_rs: set[str]) -> tuple[int, int]:
    """Declarations of the module whose files are under directory, in the .rs
    files of its parent directory and in the parent module's own file
    (`a/b.rs` for `a/b/x/`): (with #[rustfmt::skip] on the line directly
    above, without)."""
    module = PurePosixPath(directory.rstrip("/"))
    declaration = re.compile(r"\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+" + re.escape(module.name) + r"\s*;")
    parent_file = module.parent.as_posix() + ".rs"
    skipped = unskipped = 0
    for path in sorted(tracked_rs):
        if PurePosixPath(path).parent != module.parent and path != parent_file:
            continue
        previous = ""
        for line in (repo / path).read_text(encoding="utf-8", errors="replace").splitlines():
            if declaration.fullmatch(line.rstrip()):
                if previous == "#[rustfmt::skip]":
                    skipped += 1
                else:
                    unskipped += 1
            if line.strip():
                previous = line.strip()
    return skipped, unskipped


def list_at(repo: Path, base: str, name: str) -> str | None:
    """The list's text at the base commit, or None if it has none."""
    result = subprocess.run(
        ["git", "show", f"{base}:{name}"], cwd=repo, capture_output=True
    )
    if result.returncode != 0:
        exists = subprocess.run(
            ["git", "cat-file", "-e", f"{base}^{{commit}}"], cwd=repo, capture_output=True
        )
        if exists.returncode != 0:
            raise CheckError(f"base commit {base} is not available")
        return None
    return result.stdout.decode("utf-8")


def check(args: argparse.Namespace) -> int:
    repo = Path(args.repo).resolve()
    limits = Limits(args.memory_limit, args.cpu_seconds, args.wall_seconds)
    env = tool_env(Path(args.toolchain_bin))
    report = Report()

    # Rulings: those on this commit's list and, with --base-ref, on the base's.
    rulings = set(read_repo_list(repo, RULINGS_LIST, 2, report))
    base_rulings: set[str] | None = None
    if args.base_ref:
        base_text = list_at(repo, args.base_ref, RULINGS_LIST)
        if base_text is not None:
            base_rulings = set(read_list(base_text, 2, f"{RULINGS_LIST}@base", Report()))

    def check_ruling(where: str, name: str, ruling: str) -> None:
        if ruling not in rulings:
            report.fail(where, None, f"{name}: ruling {ruling!r} is not on {RULINGS_LIST}")
        elif base_rulings is not None and ruling not in base_rulings:
            report.fail(where, None, f"{name}: ruling {ruling!r} is not on the base's {RULINGS_LIST}: land it first")
    rustfmt, cargo = check_tools(Path(args.toolchain_bin), env, args.expected_rustfmt, args.expected_cargo)
    tracked = git_files(repo)
    tracked_rs = git_files(repo, "*.rs")
    # The root configuration, passed explicitly, so that nothing above the
    # checkout or in the home directory applies.
    if ROOT_CONFIG not in tracked:
        raise CheckError(f"the repository root needs a tracked {ROOT_CONFIG}")
    if "." + ROOT_CONFIG in tracked:
        report.fail("." + ROOT_CONFIG, None, f"a second root configuration: keep {ROOT_CONFIG} only")
    if COMMENT_OPTIONS.search((repo / ROOT_CONFIG).read_text(encoding="utf-8")):
        report.fail(ROOT_CONFIG, None, "wrap_comments and normalize_comments must stay off: they rewrite comments")

    # Vendored upstream crates: whole `vendor/<crate>/` directories only.
    vendored: list[str] = []
    for directory, (ruling, _reason) in sorted(read_repo_list(repo, VENDORED_LIST, 3, report).items()):
        parts = directory.split("/")
        if len(parts) != 3 or parts[0] != "vendor" or not parts[1] or parts[2] or parts[1] in (".", ".."):
            report.fail(directory, None, f"{VENDORED_LIST} may only list vendor/<crate>/ directories")
            continue
        check_ruling(directory, VENDORED_LIST, ruling)
        if not any(path.startswith(directory) for path in tracked_rs):
            report.fail(directory, None, f"no tracked Rust files: remove its line from {VENDORED_LIST}")
        vendored.append(directory)

    def is_vendored(path: str) -> bool:
        return any(path.startswith(directory) for directory in vendored)

    manifests = [
        path for path in tracked
        if PurePosixPath(path).name == "Cargo.toml" and path != "Cargo.toml" and not is_vendored(path)
    ]
    roots = [root for root in find_roots(cargo, repo, env, manifests) if not is_vendored(root.path)]

    not_visited = read_repo_list(repo, NOT_VISITED_LIST, 3, report)
    for path, (ruling, _reason) in sorted(not_visited.items()):
        check_ruling(path, NOT_VISITED_LIST, ruling)
    stdin_listed = read_repo_list(repo, STDIN_LIST, 4, report)
    for name, entries in ((NOT_VISITED_LIST, not_visited), (STDIN_LIST, stdin_listed)):
        for path in sorted(entries):
            if is_vendored(path):
                report.fail(path, None, f"listed in {name} but under a vendored directory")
    # Directory lines: the files of a module under #[rustfmt::skip].
    skipped_dirs = sorted(path for path in not_visited if path.endswith("/"))
    for directory in skipped_dirs:
        module = PurePosixPath(directory.rstrip("/"))
        if not directory.rstrip("/") or module.name in (".", "..") or "//" in directory:
            report.fail(directory, None, f"{NOT_VISITED_LIST}: not a module directory")
            continue
        if not any(path.startswith(directory) for path in tracked_rs):
            report.fail(directory, None, f"listed in {NOT_VISITED_LIST} but holds no tracked .rs file")
        skipped, unskipped = skip_declarations(repo, directory, tracked_rs)
        if not skipped or unskipped:
            where = module.parent.as_posix()
            report.fail(
                directory, None,
                f"listed in {NOT_VISITED_LIST}, but no .rs file in {where}/ declares `mod {module.name};` "
                "directly under #[rustfmt::skip]" if not skipped else
                f"listed in {NOT_VISITED_LIST}, but a .rs file in {where}/ declares `mod {module.name};` "
                "without #[rustfmt::skip] directly above it",
            )

    def in_skipped_dir(path: str) -> bool:
        return any(path.startswith(directory) for directory in skipped_dirs)

    for name, entries in ((NOT_VISITED_LIST, not_visited), (STDIN_LIST, stdin_listed)):
        for path in sorted(entries):
            if not path.endswith("/") and in_skipped_dir(path):
                report.fail(path, None, f"listed in {name} but under a directory line of {NOT_VISITED_LIST}")
    for path in sorted(set(not_visited) & set(stdin_listed)):
        report.fail(path, None, f"listed in both {NOT_VISITED_LIST} and {STDIN_LIST}")
    listing_limit = read_repo_list(repo, LISTING_LIMIT_LIST, 3, report)
    root_paths = {root.path for root in roots}
    for path in sorted(set(listing_limit) - root_paths):
        report.fail(path, None, f"listed in {LISTING_LIMIT_LIST} but not a target root")
    for path, (ruling, _reason) in sorted(listing_limit.items()):
        check_ruling(path, LISTING_LIMIT_LIST, ruling)

    # Visited files, listed in a copy whose path is chosen now.
    planned: dict[tuple[str, str], int] = {}
    limited: list[Root] = []
    workdir = Path(tempfile.mkdtemp(prefix=f"fmt-{secrets.token_hex(16)}-"))
    try:
        copy = copy_for_listing(repo, listing_files(tracked), workdir / "r")
        listing_ok = True
        for root in sorted(roots, key=lambda r: (r.path, r.edition)):
            if root.path in listing_limit:
                # Its listing must still fail; its failure is not reported.
                if list_visited(rustfmt, root, copy, limits, env, Report()) is not None:
                    report.fail(root.path, root.edition, f"listing now succeeds: remove its line from {LISTING_LIMIT_LIST}")
                    listing_ok = False
                else:
                    limited.append(root)
                continue
            visited = list_visited(rustfmt, root, copy, limits, env, report)
            if visited is None:
                listing_ok = False
                continue
            for path in visited:
                if is_vendored(path):
                    continue
                planned[(path, root.edition)] = planned.get((path, root.edition), 0) + 1
    finally:
        shutil.rmtree(workdir, ignore_errors=True)

    visited_paths = {path for path, _ in planned}
    # Files of a listing-limit root's package that no other root visits.
    for root in limited:
        directory = "" if root.package_dir in ("", ".") else root.package_dir + "/"
        for path in sorted(tracked_rs):
            if (
                path.startswith(directory)
                and path not in visited_paths
                and path not in not_visited
                and not in_skipped_dir(path)
                and path not in stdin_listed
                and not is_vendored(path)
            ):
                planned[(path, root.edition)] = planned.get((path, root.edition), 0) + 1
    # Files no root reaches, checked from stdin with their listed edition.
    for path, (edition, ruling, _reason) in sorted(stdin_listed.items()):
        if edition not in EDITIONS:
            report.fail(path, None, f"{STDIN_LIST}: edition {edition!r} is not one of {', '.join(EDITIONS)}")
            continue
        check_ruling(path, STDIN_LIST, ruling)
        if path not in tracked_rs:
            report.fail(path, None, f"listed in {STDIN_LIST} but not a tracked .rs file")
            continue
        if path in visited_paths:
            report.fail(path, None, f"listed in {STDIN_LIST} but visited: remove its line")
            continue
        planned[(path, edition)] = planned.get((path, edition), 0) + 1
    covered_paths = {path for path, _ in planned}
    # Every file is checked with the repository's root configuration, so a
    # nested configuration would be ignored for the files under it. Refuse a
    # nested configuration with a visited file under its directory.
    for path in sorted(tracked):
        name = PurePosixPath(path)
        if name.name in ("rustfmt.toml", ".rustfmt.toml") and len(name.parts) > 1:
            directory = name.parent.as_posix() + "/"
            if any(covered.startswith(directory) for covered in covered_paths):
                report.fail(path, None, "nested rustfmt configuration over visited files is not supported")
    for path in sorted(covered_paths - tracked):
        report.fail(path, None, "visited but not a tracked file")

    # Each visited file, once per edition, through stdin. A file no listing
    # showed also gets the probe.
    results: dict[tuple[str, str], str] = {}
    for path, edition in sorted(planned):
        if path not in tracked:
            continue
        outcome, cause = check_file(
            rustfmt, path, edition, repo, limits, env, probe=path not in visited_paths
        )
        results[(path, edition)] = outcome
        if outcome == "error":
            report.fail(path, edition, cause or "error")

    # Nothing skipped.
    for path in sorted(not_visited):
        if path.endswith("/"):
            under = sorted(visited for visited in visited_paths if visited.startswith(path))
            if under:
                report.fail(path, None, f"listed in {NOT_VISITED_LIST} but visited ({len(under)} files, first {under[0]})")
        elif path not in tracked:
            report.fail(path, None, f"listed in {NOT_VISITED_LIST} but not tracked")
        elif path in visited_paths:
            report.fail(path, None, f"listed in {NOT_VISITED_LIST} but visited")
    if listing_ok:
        for path in sorted(tracked_rs - covered_paths - set(not_visited)):
            if not is_vendored(path) and not in_skipped_dir(path):
                report.fail(path, None, "skipped: not visited and not listed")
    else:
        report.notes.append("skipped-file check not run: a listing failed")

    # The baseline, which may only shrink.
    baseline = read_repo_list(repo, BASELINE, 4, report)
    group_lists = {
        "frozen-R7": read_path_list(Path(args.frozen_list) if args.frozen_list else None),
        "replacement": read_path_list(Path(args.replacement_list) if args.replacement_list else None),
    }
    for path in sorted(baseline):
        digest, group, ruling = baseline[path]
        if group not in BASELINE_GROUPS:
            report.fail(path, None, f"baseline group {group!r} is not one of {', '.join(BASELINE_GROUPS)}")
            continue
        members = group_lists[group]
        if members is None:
            report.fail(path, None, f"baseline group {group} cannot be confirmed: its list is missing")
        elif path not in members:
            report.fail(path, None, f"baseline says {group}, but the {group} list does not hold it")
        check_ruling(path, BASELINE, ruling)
        if path not in tracked:
            report.fail(path, None, "baselined but not tracked")
            continue
        if hashlib.sha256((repo / path).read_bytes()).hexdigest() != digest:
            report.fail(path, None, "baselined file changed: format it or replace it, and remove its line")
        outcomes = [outcome for (p, _), outcome in results.items() if p == path]
        if not outcomes:
            report.fail(path, None, "baselined but not visited")
        elif "unformatted" not in outcomes:
            report.fail(path, None, "baselined file is now formatted: remove its line")
    for (path, edition), outcome in sorted(results.items()):
        if outcome == "unformatted" and path not in baseline:
            report.fail(path, edition, "not formatted")

    new_lines = 0
    if args.base_ref:
        base = args.base_ref[:12]
        current = {
            BASELINE: (baseline, 4),
            LISTING_LIMIT_LIST: (listing_limit, 3),
            NOT_VISITED_LIST: (not_visited, 2),
            STDIN_LIST: (stdin_listed, 4),
            VENDORED_LIST: ({directory: [] for directory in vendored}, 3),
        }
        for name, (entries, fields) in current.items():
            old_text = list_at(repo, args.base_ref, name)
            if old_text is None:
                report.notes.append(f"base {base} has no {name}: {len(entries)} initial entries")
                continue
            old = read_list(old_text, fields, f"{name}@base", Report())
            for path in sorted(set(entries) - set(old)):
                if name in (BASELINE, LISTING_LIMIT_LIST):
                    report.fail(path, None, f"new line in {name}: it may only shrink")
                else:
                    new_lines += 1
                    report.notes.append(f"new line in {name} since {base}: {path}")
            if name == BASELINE:
                # A line kept from the base must be the base's line.
                for path in sorted(set(entries) & set(old)):
                    if entries[path] != old[path]:
                        report.fail(path, None, f"baseline line differs from {base}'s: it may only shrink")

    for line in report.failures:
        print(line)
    for line in report.notes:
        print("note:", line)
    status = "OK" if not report.failures else "FAIL"
    print(
        f"rust-format: {status}: {len(roots)} roots ({len(limited)} listing-limit), "
        f"{len(visited_paths)} visited files, {len(covered_paths) - len(visited_paths)} more from stdin "
        f"({len(stdin_listed)} listed), {len(vendored)} vendored directories "
        f"({sum(1 for path in tracked_rs if is_vendored(path))} files), "
        f"{len(results)} checks of {len(planned)} planned, {len(baseline)} baselined, "
        f"{len(not_visited)} listed as not visited "
        f"({len(skipped_dirs)} directories, {sum(1 for path in tracked_rs if in_skipped_dir(path))} files), "
        f"{len(report.failures)} failures"
        + (f", {new_lines} new list lines since the base (see notes)" if args.base_ref else "")
    )
    return 0 if not report.failures else 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--toolchain-bin", required=True, help="directory holding the pinned rustfmt and cargo")
    parser.add_argument("--repo", default=".")
    parser.add_argument("--base-ref", help="commit whose baseline this one may not grow")
    parser.add_argument("--replacement-list", help="the licence guard's list of files awaiting replacement")
    parser.add_argument("--frozen-list", help="the list of frozen (R7) files")
    parser.add_argument("--expected-rustfmt", default=EXPECTED_RUSTFMT)
    parser.add_argument("--expected-cargo", default=EXPECTED_CARGO)
    parser.add_argument("--memory-limit", type=int, default=MEMORY_LIMIT)
    parser.add_argument("--cpu-seconds", type=int, default=CPU_SECONDS)
    parser.add_argument("--wall-seconds", type=int, default=WALL_SECONDS)
    args = parser.parse_args(argv)
    try:
        return check(args)
    except CheckError as error:
        print(f"rust-format: FAIL: {error}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
