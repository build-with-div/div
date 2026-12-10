#!/usr/bin/env python3
"""Check the licence of every dependency Div ships or runs in CI.

    python tools/licensing/check_dependency_licences.py
    python tools/licensing/check_dependency_licences.py --offline   # local runs

Covers, transitively:

- Cargo: every package `cargo metadata --locked --all-features` reports for
  the manifests in CARGO_MANIFESTS (all targets, all features). Workspace
  members are Div's own code and are skipped; vendored path packages are
  checked like registry ones. Lockfiles in CARGO_SUBSET_LOCKS cannot be
  resolved on their own (their manifest is a template); every package they
  lock must be one of the checked packages or a path package.
- npm: every package in the package-lock.json files in NPM_LOCKS, including
  optional and development packages, by the lockfile's `license` field.
- CI tools: every `pip install`, `npm install` and `cargo install` in
  .github/workflows must pin a version that licensing/dependencies.toml
  lists in a `[[tool]]` entry.

A dependency passes when its declared licence is an SPDX expression the
allowlist satisfies (tools/licensing/common.py), or when an `[[exception]]`
in licensing/dependencies.toml names its exact ecosystem, name, version and
declared licence (NONE when it declares none). An exception's status is
`approved` (reviewed and accepted) or `pending_user_decision` (held at that
exact version until the user decides, not accepted, and printed on every
run); any new package or version outside the allowlist fails either way. Every tracked lockfile must be checked
or listed in `[[ignored_lockfile]]` with a reason.

Limits: Cargo and npm report the licence a package declares. A package that
builds or bundles native code (skia-bindings, for example) is checked by its
declaration only; `[[bundled]]` records in licensing/dependencies.toml name
what such packages bundle.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing.common import ROOT, SpdxError, parse_spdx, spdx_allowed, tracked_files  # noqa: E402

DATA = "licensing/dependencies.toml"
CARGO_MANIFESTS = (
    "Cargo.toml",
    "fuzz/Cargo.toml",
    "site/showcase/Cargo.toml",
    "site/tools/style-table/Cargo.toml",
)
CARGO_SUBSET_LOCKS = ("tools/qualification/native_collapsed_tables/consumer/Cargo.lock",)
NPM_LOCKS = (
    "site/package-lock.json",
    "tests/fidelity/components/reference/package-lock.json",
)
LOCKFILE_NAMES = frozenset({
    "Cargo.lock", "package-lock.json", "npm-shrinkwrap.json", "yarn.lock", "pnpm-lock.yaml",
    "poetry.lock", "uv.lock", "Pipfile.lock",
})
REQUIREMENTS = re.compile(r"(?:^|/)requirements[^/]*\.txt$")
WORKFLOWS = ".github/workflows"


@dataclass(frozen=True)
class Package:
    ecosystem: str
    name: str
    version: str
    licence: str | None
    where: str

    def label(self) -> str:
        return f"{self.ecosystem} {self.name} {self.version} ({self.where})"


@dataclass(frozen=True)
class Exception_:
    ecosystem: str
    name: str
    version: str
    licence: str
    kind: str
    reason: str
    status: str


STATUSES = ("approved", "pending_user_decision")


@dataclass(frozen=True)
class Tool:
    ecosystem: str
    name: str
    version: str
    spdx: str
    evidence: str


@dataclass
class Data:
    exceptions: list[Exception_]
    tools: list[Tool]
    ignored_lockfiles: dict[str, str]


def load_data(path: Path) -> Data:
    raw = tomllib.loads(path.read_text(encoding="utf-8"))
    if raw.get("schema") != 1:
        raise ValueError(f"{DATA}: schema must be 1")
    exceptions = []
    for row in raw.get("exception", []):
        for key in ("ecosystem", "name", "version", "licence", "kind", "reason", "status"):
            if not str(row.get(key, "")).strip():
                raise ValueError(f"{DATA}: an exception lacks {key}: {row.get('name')}")
        if row["status"] not in STATUSES:
            raise ValueError(f"{DATA}: exception {row['name']}: status must be one of {', '.join(STATUSES)}")
        exceptions.append(Exception_(row["ecosystem"], row["name"], row["version"], row["licence"],
                                     row["kind"], row["reason"], row["status"]))
    tools = []
    for row in raw.get("tool", []):
        for key in ("ecosystem", "name", "version", "spdx", "evidence"):
            if not str(row.get(key, "")).strip():
                raise ValueError(f"{DATA}: a tool lacks {key}: {row.get('name')}")
        tools.append(Tool(row["ecosystem"], row["name"], row["version"], row["spdx"], row["evidence"]))
    for row in raw.get("bundled", []):
        for key in ("name", "source", "licence", "note"):
            if not str(row.get(key, "")).strip():
                raise ValueError(f"{DATA}: a bundled record lacks {key}: {row.get('name')}")
    ignored = {}
    for row in raw.get("ignored_lockfile", []):
        if not str(row.get("reason", "")).strip():
            raise ValueError(f"{DATA}: ignored lockfile {row.get('path')} needs a reason")
        ignored[row["path"]] = row["reason"]
    return Data(exceptions, tools, ignored)


def licence_ok(licence: str | None) -> bool:
    if not licence:
        return False
    try:
        return spdx_allowed(licence)
    except SpdxError:
        return False


def cargo_packages(root: Path, manifest: str, offline: bool) -> list[Package]:
    command = ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1",
               "--manifest-path", str(root / manifest)]
    if offline:
        command.append("--offline")
    result = subprocess.run(command, cwd=root, capture_output=True)
    if result.returncode != 0:
        tail = result.stderr.decode("utf-8", errors="replace").strip().splitlines()[-1:]
        raise RuntimeError(f"cargo metadata failed for {manifest}: {' '.join(tail)}")
    metadata = json.loads(result.stdout.decode("utf-8"))
    members = set(metadata.get("workspace_members", []))
    packages = []
    for package in metadata["packages"]:
        if package["id"] in members:
            continue
        licence = package.get("license")
        if not licence and package.get("license_file"):
            licence = "LicenseRef-file"
        packages.append(Package("cargo", package["name"], package["version"], licence, manifest))
    return packages


def cargo_subset(root: Path, lock: str, checked: set[tuple[str, str]]) -> list[str]:
    errors = []
    for package in tomllib.loads((root / lock).read_text(encoding="utf-8")).get("package", []):
        if "source" not in package:
            continue  # a path package: the lockfile's own crate
        if (package["name"], package["version"]) not in checked:
            errors.append(f"{lock}: cargo {package['name']} {package['version']} is not in any checked "
                          f"Cargo lockfile; add its manifest to CARGO_MANIFESTS")
    return errors


def npm_packages(root: Path, lock: str) -> list[Package]:
    data = json.loads((root / lock).read_text(encoding="utf-8"))
    if data.get("lockfileVersion", 0) < 2 or "packages" not in data:
        raise RuntimeError(f"{lock}: lockfileVersion 2 or later is required")
    packages = []
    for key, entry in data["packages"].items():
        if key == "" or entry.get("link"):
            continue  # the project itself, or a workspace link
        name = entry.get("name") or key.rsplit("node_modules/", 1)[-1]
        licence = entry.get("license")
        if isinstance(licence, dict):
            licence = licence.get("type")
        packages.append(Package("npm", name, entry.get("version", "?"), licence, lock))
    return packages


_PIP = re.compile(r"\bpip3?\s+install\b(.*)")
_NPM = re.compile(r"\bnpm\s+(?:install|i|add)\b(.*)")
_CARGO = re.compile(r"\bcargo(?:\s+\+\S+)?\s+install\b(.*)")


def workflow_commands(text: str) -> list[tuple[int, str]]:
    """Shell lines of a workflow, with backslash continuations joined."""
    out, buffer, start = [], "", 0
    for number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if not buffer:
            start = number
        if stripped.endswith("\\"):
            buffer += stripped[:-1] + " "
            continue
        out.append((start, buffer + stripped))
        buffer = ""
    if buffer:
        out.append((start, buffer))
    return out


def _arguments(rest: str) -> list[str]:
    rest = re.split(r"\s(?:&&|\|\||;|\|)\s", rest)[0]
    try:
        return shlex.split(rest, comments=True)
    except ValueError:
        return rest.split()


def ci_installs(root: Path) -> tuple[list[tuple[str, str, str, str]], list[str]]:
    """(ecosystem, name, version, where) for each install, and errors for
    installs without a version."""
    installs, errors = [], []
    for workflow in sorted((root / WORKFLOWS).glob("*.y*ml")):
        where = PurePosixPath(WORKFLOWS, workflow.name)
        for line, command in workflow_commands(workflow.read_text(encoding="utf-8")):
            command = command.lstrip("- ").removeprefix("run:").strip()
            for regex, ecosystem in ((_PIP, "pip"), (_NPM, "npm"), (_CARGO, "cargo")):
                match = regex.search(command)
                if not match:
                    continue
                args = _arguments(match.group(1))
                if ecosystem == "npm" and not args_have_packages(args):
                    continue  # `npm ci` / `npm install` of a lockfile: checked with NPM_LOCKS
                for name, version in pinned(ecosystem, args):
                    label = f"{where}:{line}"
                    if version is None:
                        errors.append(f"{label}: {ecosystem} install of {name} has no pinned version")
                    else:
                        installs.append((ecosystem, name, version, label))
    return installs, errors


def args_have_packages(args: list[str]) -> bool:
    return any(not a.startswith("-") and "$" not in a and "/" not in a for a in args)


_VALUE_FLAGS = {
    "pip": {"-r", "--requirement", "-c", "--constraint", "-i", "--index-url", "--extra-index-url", "-t",
            "--target", "--prefix", "--root", "-f", "--find-links"},
    "npm": {"--prefix", "--registry", "--cache"},
    "cargo": {"--root", "--target", "--target-dir", "--features", "--git", "--branch", "--tag", "--rev",
              "--path", "--registry", "--index", "--profile", "-j", "--jobs", "--bin", "--example"},
}


def pinned(ecosystem: str, args: list[str]) -> list[tuple[str, str | None]]:
    out: list[tuple[str, str | None]] = []
    skip = False
    version_flag = None
    names = []
    for index, arg in enumerate(args):
        if skip:
            skip = False
            continue
        if ecosystem == "cargo" and arg in ("--version", "--vers"):
            version_flag = args[index + 1] if index + 1 < len(args) else None
            skip = True
            continue
        if arg in _VALUE_FLAGS[ecosystem]:
            skip = True
            continue
        if arg.startswith("-"):
            continue
        names.append(arg)
    for name in names:
        if ecosystem == "pip":
            match = re.fullmatch(r"([A-Za-z0-9_.\-\[\]]+)==([A-Za-z0-9_.+\-]+)", name)
            out.append((match.group(1), match.group(2)) if match else (re.split(r"[<>=!~]", name)[0], None))
        elif ecosystem == "npm":
            match = re.fullmatch(r"(@?[^@\s]+)@(\d[\w.+\-]*)", name)
            out.append((match.group(1), match.group(2)) if match else (name, None))
        else:
            version = version_flag.lstrip("=") if version_flag and version_flag.startswith("=") else None
            out.append((name, version))
    return out


def tracked_lockfiles(tracked: list[str]) -> list[str]:
    return sorted(p for p in tracked if PurePosixPath(p).name in LOCKFILE_NAMES or REQUIREMENTS.search(p))


def check(root: Path, offline: bool = False) -> tuple[list[str], dict[str, int], list[str]]:
    """Errors, package counts by ecosystem, and the exceptions that applied."""
    data = load_data(root / DATA)
    errors: list[str] = []
    counts: dict[str, int] = {}
    used: set[Exception_] = set()
    by_key = {(e.ecosystem, e.name, e.version): e for e in data.exceptions}

    def judge(package: Package) -> None:
        if licence_ok(package.licence):
            return
        exception = by_key.get((package.ecosystem, package.name, package.version))
        if exception and exception.licence == (package.licence or "NONE"):
            used.add(exception)
            return
        declared = package.licence or "no licence declared"
        errors.append(f"{package.label()}: {declared} is not on the allowlist and has no reviewed exception")

    checked_cargo: set[tuple[str, str]] = set()
    seen: set[tuple[str, str, str, str | None]] = set()
    for manifest in CARGO_MANIFESTS:
        try:
            packages = cargo_packages(root, manifest, offline)
        except RuntimeError as error:
            errors.append(str(error))
            continue
        for package in packages:
            checked_cargo.add((package.name, package.version))
            key = (package.ecosystem, package.name, package.version, package.licence)
            if key in seen:
                continue
            seen.add(key)
            judge(package)
    counts["cargo"] = len({(n, v) for n, v in checked_cargo})
    for lock in CARGO_SUBSET_LOCKS:
        errors += cargo_subset(root, lock, checked_cargo)

    npm_seen: set[tuple[str, str]] = set()
    for lock in NPM_LOCKS:
        for package in npm_packages(root, lock):
            npm_seen.add((package.name, package.version))
            judge(package)
    counts["npm"] = len(npm_seen)

    installs, install_errors = ci_installs(root)
    errors += install_errors
    tools = {(t.ecosystem, t.name.lower(), t.version): t for t in data.tools}
    for ecosystem, name, version, where in installs:
        tool = tools.get((ecosystem, name.lower(), version))
        if tool is None:
            errors.append(f"{where}: {ecosystem} {name} {version} is not a reviewed [[tool]] in {DATA}")
            continue
        package = Package(ecosystem, name, version, tool.spdx, where)
        judge(package)
    counts["CI tools"] = len({(e, n.lower(), v) for e, n, v, _ in installs})

    tracked = tracked_files(root)
    covered = {str(PurePosixPath(m).parent / "Cargo.lock").removeprefix("./") for m in CARGO_MANIFESTS}
    covered |= set(CARGO_SUBSET_LOCKS) | set(NPM_LOCKS)
    for lock in tracked_lockfiles(tracked):
        if lock not in covered and lock not in data.ignored_lockfiles:
            errors.append(f"{lock}: a lockfile this check neither reads nor lists in [[ignored_lockfile]]")
    for lock in sorted(data.ignored_lockfiles):
        if lock not in tracked:
            errors.append(f"{DATA}: ignored lockfile {lock} is not tracked; remove the entry")
    for exception in data.exceptions:
        if exception not in used:
            errors.append(f"{DATA}: exception {exception.ecosystem} {exception.name} {exception.version} "
                          f"matches no dependency; remove it")
    return errors, counts, sorted(f"{e.ecosystem} {e.name} {e.version} {e.licence} ({e.kind}, {e.status})"
                                  for e in used)


def main(argv: list[str] | None = None, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--offline", action="store_true", help="pass --offline to cargo metadata")
    args = parser.parse_args(argv)
    try:
        errors, counts, used = check(root, args.offline)
    except (ValueError, RuntimeError, tomllib.TOMLDecodeError) as error:
        print(error, file=sys.stderr)
        return 1
    for error in errors:
        print(error, file=sys.stderr)
    pending = [label for label in used if label.endswith(", pending_user_decision)")]
    for label in pending:
        print(f"PENDING USER DECISION (held at this exact version, not accepted): {label}")
    summary = ", ".join(f"{count} {name}" for name, count in counts.items())
    print(f"dependency licences: {summary}; {len(used) - len(pending)} approved exceptions and "
          f"{len(pending)} pending a user decision applied; {len(errors)} errors")
    return 1 if errors else 0


if __name__ == "__main__":
    os.environ.setdefault("PYTHONUTF8", "1")
    raise SystemExit(main())
