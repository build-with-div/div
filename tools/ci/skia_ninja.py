#!/usr/bin/env python3
"""Reuse Skia's compiled libraries between cargo builds: a stand-in for ninja.

rust-skia's build script has GN write Skia's build files, runs
`ninja -C <OUT_DIR>/skia <libraries>` and then compiles the Rust bindings.
Cargo runs that script once for every set of features, profile and lockfile,
so one CI job compiled the same Skia three to five times, at 6 to 12 minutes
each. This tool keeps the libraries of the first compile and hands them to
every later build that is the same build.

    python tools/ci/skia_ninja.py install --root out/skia-ninja [--audit]
    python tools/ci/skia_ninja.py report --root out/skia-ninja

`install` puts an executable called `ninja` ahead of the real one on PATH, so
no Skia setting changes: apps and jobs still name `ninja` themselves. For a
Skia build it copies the libraries out of `<root>/store` or runs the real
ninja and stores what that built. Any other ninja command line goes to the
real ninja as it is. GN, the bindings and everything cargo does run as before.

Two builds are the same only if all of this is equal. None of it is declared
by a person; it is read from the build itself:

- The ninja files GN wrote, byte for byte. They hold each command in full:
  optimisation level, SKIA_GN_ARGS, defines, features, tool and SDK paths.
- The compilers and archivers those files run, by content and version, and
  where clang searches for headers (which includes the GCC it selected).
- The environment variables that change what those tools produce.
- Every file the stored build read, by content: the inputs in ninja's graph
  and the headers in its dependency log, the system's as well as Skia's.

If anything differs, or an archive is damaged, Skia compiles from source and
the report says why. One case is out of reach, as it is for every compiler
cache: a new header that would shadow one the stored build read. `--audit`
covers it. It compiles from source even when an archive matches and fails the
build unless both hold the same bytes; the weekly CI runs use it. (Windows
objects carry the time they were compiled, which the audit leaves out.)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

STAND_IN_SOURCE = Path(__file__).with_name("skia_ninja_stand_in") / "src" / "main.rs"
# Part of every identity: raise it when the meaning of an archive changes.
FORMAT = 1
MANIFEST = "archive.json"

# The ninja rules whose programs decide the bytes of a static library.
COMPILE_RULES = ("cc", "cxx", "asm", "alink")

# Variables that change what clang, clang-cl, ar or lld-link write without
# appearing in a ninja file.
ENVIRONMENT = (
    "CCC_OVERRIDE_OPTIONS",
    "CL",
    "COMPILER_PATH",
    "CPATH",
    "CPLUS_INCLUDE_PATH",
    "C_INCLUDE_PATH",
    "EXTERNAL_INCLUDE",
    "GCC_EXEC_PREFIX",
    "INCLUDE",
    "LINK",
    "SDKROOT",
    "SOURCE_DATE_EPOCH",
    "VCINSTALLDIR",
    "VCToolsInstallDir",
    "WindowsSdkDir",
    "ZERO_AR_DATE",
    "_CL_",
    "_LINK_",
)


class Problem(Exception):
    """A reason not to use or not to store an archive."""


@dataclass(frozen=True)
class SkiaBuild:
    """`ninja -C <directory> <targets>`, as rust-skia's build script runs it."""

    directory: Path
    targets: tuple[str, ...]


def skia_build(arguments: list[str]) -> SkiaBuild | None:
    """The Skia build these ninja arguments ask for, or None for anything else."""
    if len(arguments) < 3 or arguments[0] != "-C":
        return None
    directory, targets = Path(arguments[1]), tuple(arguments[2:])
    if "skia" not in targets or any(target.startswith("-") for target in targets):
        return None
    if not all((directory / name).is_file() for name in ("build.ninja", "toolchain.ninja")):
        return None
    return SkiaBuild(directory, targets)


def sha256_file(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def sha256_json(value: object) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode("utf-8")).hexdigest()


def digests(directory: Path, names: list[str]) -> dict[str, str | None]:
    """The sha256 of each file, named as ninja names it; None if there is no such file."""

    def digest(name: str) -> str | None:
        path = directory / name
        return sha256_file(path) if path.is_file() else None

    with ThreadPoolExecutor(max_workers=8) as pool:
        return dict(zip(names, pool.map(digest, names)))


# --------------------------------------------------------------------------
# What a build is made of


def ninja_files(directory: Path) -> dict[str, str]:
    """GN's output, by file and content: every command of the build, and GN's own arguments."""
    files = [*directory.glob("*.gn"), *directory.rglob("*.ninja")]
    return {path.relative_to(directory).as_posix(): sha256_file(path) for path in sorted(files)}


def tool_programs(toolchain: str) -> list[str]:
    """The programs that toolchain.ninja's compile and archive rules run.

    Python only runs Skia's own file helpers there, so its version is left out.
    """
    programs: set[str] = set()
    rule = ""
    for line in toolchain.splitlines():
        if line.startswith("rule "):
            rule = line.split()[1]
        elif rule in COMPILE_RULES and line.startswith("  command = "):
            for command in line.removeprefix("  command = ").split(" && "):
                match = re.match(r'\s*(?:"([^"]+)"|(\S+))', command)
                if match:
                    programs.add(match.group(1) or match.group(2))
    return sorted(program for program in programs if not Path(program).stem.lower().startswith("python"))


def output_of(command: list[str], cwd: Path | None = None) -> tuple[str, str]:
    result = subprocess.run(
        command, cwd=cwd, stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", errors="replace"
    )
    return result.stdout, result.stderr


def tool_identity(program: str) -> dict[str, object]:
    """What `program` is: its content, its version and where it finds headers.

    A Linux clang is a small executable over shared libraries. Its version
    string holds the distribution's package revision, which covers those.
    """
    path = shutil.which(program)
    if path is None:
        return {"missing": True}
    identity: dict[str, object] = {
        "sha256": sha256_file(Path(os.path.realpath(path))),
        "version": output_of([path, "--version"])[0].splitlines()[:4],
    }
    # clang-cl gets its search list from the ninja files and INCLUDE instead.
    if re.fullmatch(r"clang(\+\+)?(-[0-9]+)?(\.exe)?", Path(path).name):
        # From a fixed directory, because clang prints the current one.
        root = Path(path).resolve().anchor
        identity["search"] = {
            language: output_of([path, "-v", "-E", "-x", language, os.devnull], cwd=Path(root))[1].splitlines()
            for language in ("c", "c++")
        }
    return identity


def identify(build: SkiaBuild) -> dict[str, object]:
    """Everything known before compiling that decides the libraries' bytes."""
    toolchain = (build.directory / "toolchain.ninja").read_text(encoding="utf-8")
    programs = tool_programs(toolchain)
    if not programs:
        raise Problem("toolchain.ninja names no compiler")
    return {
        "format": FORMAT,
        "targets": list(build.targets),
        "ninja": ninja_files(build.directory),
        "tools": {program: tool_identity(program) for program in programs},
        "environment": {name: os.environ[name] for name in ENVIRONMENT if os.environ.get(name)},
    }


def unquoted(line: str) -> str:
    """A path as `ninja -t inputs` prints it: escaped for the shell if need be."""
    if os.name == "nt":
        return line.strip('"')
    return "".join(shlex.split(line))


def input_names(ninja: list[str], build: SkiaBuild) -> list[str]:
    """Every file outside the build directory that a finished build read."""
    graph, errors = output_of([*ninja, "-t", "inputs", *build.targets], cwd=build.directory)
    names = {unquoted(line) for line in graph.splitlines() if line.strip()}
    if not names:
        raise Problem(f"ninja listed no inputs: {errors.strip()}")
    headers, errors = output_of([*ninja, "-t", "deps"], cwd=build.directory)
    recorded = 0
    for line in headers.splitlines():
        if line.startswith("    "):
            names.add(line.strip())
        elif line.strip():
            if not line.endswith("(VALID)"):
                raise Problem(f"ninja's dependency log is incomplete: {line.strip()}")
            recorded += 1
    if not recorded:
        raise Problem(f"ninja recorded no headers: {errors.strip()}")
    inside = os.path.normcase(os.path.realpath(build.directory)) + os.sep
    return sorted(
        name
        for name in names
        if not os.path.normcase(os.path.realpath(build.directory / name)).startswith(inside)
    )


def library_names(directory: Path) -> list[str]:
    """What ninja leaves for rust-skia: static libraries, and ICU's data on Windows.

    rust-skia compiles its own bindings library into the same directory later.
    """
    return sorted(
        path.name
        for path in directory.iterdir()
        if path.is_file()
        and (path.suffix in (".a", ".lib") or path.name == "icudtl.dat")
        and "skia-bindings" not in path.name
    )


# --------------------------------------------------------------------------
# The store: <store>/<identity>/<inputs>/{archive.json, libraries}


def differences(wanted: dict, stored: dict) -> list[str]:
    """The parts in which two identities differ, for the report."""
    parts = []
    for part in sorted(wanted.keys() | stored.keys()):
        left, right = wanted.get(part), stored.get(part)
        if left == right:
            continue
        if isinstance(left, dict) and isinstance(right, dict):
            parts += [f"{part} {name}" for name in sorted(left.keys() | right.keys()) if left.get(name) != right.get(name)]
        else:
            parts.append(part)
    return parts


def shortened(names: list[str], limit: int = 5) -> str:
    more = f" and {len(names) - limit} more" if len(names) > limit else ""
    return ", ".join(names[:limit]) + more


def read_manifest(archive: Path) -> dict:
    try:
        manifest = json.loads((archive / MANIFEST).read_text(encoding="utf-8"))
        complete = all(manifest[part] for part in ("identity", "inputs", "libraries", "compiled"))
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise Problem(f"unreadable archive {archive.name}: {error!r}") from error
    if not complete:
        raise Problem(f"unreadable archive {archive.name}: an empty part")
    return manifest


def find_archive(store: Path, identity: dict, directory: Path) -> tuple[Path | None, list[str]]:
    """The archive of this very build, or None and the reasons there is none."""
    reasons = []
    for manifest_path in sorted((store / sha256_json(identity)).glob(f"*/{MANIFEST}")):
        archive = manifest_path.parent
        try:
            stored = read_manifest(archive)["inputs"]
        except Problem as problem:
            reasons.append(str(problem))
            continue
        found = digests(directory, sorted(stored))
        changed = [name for name in found if found[name] != stored[name]]
        if not changed:
            return archive, []
        reasons.append(f"these files changed since archive {archive.name}: {shortened(changed)}")
    if not reasons:
        others = []
        for manifest_path in store.glob(f"*/*/{MANIFEST}"):
            try:
                others.append(differences(identity, read_manifest(manifest_path.parent)["identity"]))
            except Problem as problem:
                reasons.append(str(problem))
        if others:
            reasons.append(f"the closest archive differs in: {shortened(min(others, key=len))}")
        else:
            reasons.append("the store has no archive")
    return None, reasons


def restore(archive: Path, directory: Path) -> None:
    """Copy an archive's libraries into a build directory and check each one there."""
    libraries = read_manifest(archive)["libraries"]
    try:
        for name, digest in libraries.items():
            shutil.copyfile(archive / name, directory / name)
            if sha256_file(directory / name) != digest:
                raise Problem(f"archive {archive.name} is damaged: {name} is not what its source build compiled")
    except (OSError, Problem) as error:
        # Leave nothing for a source build, or the linker, to mistake for its own.
        for name in libraries:
            (directory / name).unlink(missing_ok=True)
        raise Problem(str(error)) from error


def store_build(ninja: list[str], build: SkiaBuild, identity: dict, store: Path, seconds: float) -> Path:
    """Archive a finished source build."""
    if ninja_files(build.directory) != identity["ninja"]:
        raise Problem("the ninja files changed while ninja ran")
    libraries = library_names(build.directory)
    for target in build.targets:
        if not {f"lib{target}.a", f"{target}.lib"} & set(libraries):
            raise Problem(f"ninja built no library for {target}")
    inputs = digests(build.directory, input_names(ninja, build))
    missing = [name for name, digest in inputs.items() if digest is None]
    if missing:
        raise Problem(f"ninja names inputs that are not files: {shortened(missing)}")

    manifest = {
        "identity": identity,
        "inputs": inputs,
        "libraries": digests(build.directory, libraries),
        "compiled": {
            "seconds": round(seconds),
            "at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "commit": os.environ.get("GITHUB_SHA", ""),
            "run": os.environ.get("GITHUB_RUN_ID", ""),
        },
    }
    archive = store / sha256_json(identity) / sha256_json(inputs)[:16]
    archive.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="new-archive-", dir=store.parent) as staging:
        new = Path(staging) / archive.name
        new.mkdir()
        for name in libraries:
            shutil.copyfile(build.directory / name, new / name)
        (new / MANIFEST).write_text(json.dumps(manifest, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
        if archive.exists():
            # Only a damaged archive is compiled again under its own name.
            shutil.rmtree(archive)
        new.rename(archive)
    return archive


def without_timestamps(library: bytes) -> bytes:
    """A static library with its archive and COFF timestamps set to zero.

    clang-cl stamps every object with the current time, so two compiles of the
    same source differ there and nowhere else. ELF objects have no such field.
    """
    magic = b"!<arch>\n"
    if not library.startswith(magic):
        return library
    result = bytearray(library)
    offset = len(magic)
    while offset < len(library):
        header = library[offset : offset + 60]
        if len(header) != 60 or header[58:60] != b"`\n":
            raise Problem(f"not a static library: bad member header at byte {offset}")
        result[offset + 16 : offset + 28] = b"0".ljust(12)
        size = int(header[48:58])
        data = offset + 60
        if library[data : data + 2] == b"\x64\x86":
            # IMAGE_FILE_HEADER of an x64 object.
            result[data + 4 : data + 8] = bytes(4)
        elif library[data : data + 4] == b"\0\0\xff\xff":
            # ANON_OBJECT_HEADER_BIGOBJ.
            result[data + 8 : data + 12] = bytes(4)
        offset = data + size + size % 2
    return bytes(result)


def audit_archive(archive: Path, directory: Path) -> list[str]:
    """The libraries in which an archive and a source build in `directory` differ."""

    def content(path: Path) -> bytes | None:
        return without_timestamps(path.read_bytes()) if path.is_file() else None

    names = read_manifest(archive)["libraries"].keys() | set(library_names(directory))
    return sorted(name for name in names if content(archive / name) != content(directory / name))


# --------------------------------------------------------------------------
# The stand-in


def append_record(root: Path, record: dict) -> None:
    root.mkdir(parents=True, exist_ok=True)
    with (root / "builds.jsonl").open("a", encoding="utf-8", newline="\n") as log:
        log.write(json.dumps(record, sort_keys=True) + "\n")


def archive_name(archive: Path) -> str:
    return f"{archive.parent.name}/{archive.name}"


def run(ninja: list[str], root: Path, audit: bool, arguments: list[str]) -> int:
    """Do what `ninja <arguments>` does, with an archive if this Skia is stored."""
    build = skia_build(arguments)
    if build is None:
        return subprocess.call([*ninja, *arguments])
    store = root / "store"
    started = time.monotonic()
    record: dict[str, object] = {"directory": str(build.directory)}
    identity, archive, reasons = None, None, []
    # What a source build of this directory would not have started from.
    earlier = library_names(build.directory)
    try:
        identity = identify(build)
        archive, reasons = find_archive(store, identity, build.directory)
        if archive is not None and not audit:
            restore(archive, build.directory)
            append_record(root, {
                **record, "result": "restored", "archive": archive_name(archive),
                "seconds": round(time.monotonic() - started, 1),
            })
            return 0
    except (OSError, ValueError, Problem) as error:
        archive = None
        reasons.append(str(error))
    if archive is not None:
        reasons.append("this is an audit")

    compile_started = time.monotonic()
    status = subprocess.call([*ninja, *arguments])
    seconds = time.monotonic() - compile_started
    record.update(result="compiled", seconds=round(seconds, 1), reasons=reasons)
    if status != 0:
        append_record(root, {**record, "result": "failed"})
        return status
    if archive is not None:
        # Only an audit compiles when an archive matches.
        wrong = audit_archive(archive, build.directory)
        record.update(result="audited", archive=archive_name(archive), wrong=wrong)
        append_record(root, record)
        if wrong:
            print(f"skia_ninja: archive {archive_name(archive)} differs from a source build in {wrong}", file=sys.stderr)
            return 1
        return 0
    try:
        if identity is None:
            raise Problem("this build could not be identified")
        if earlier:
            raise Problem(f"the directory already held {shortened(earlier)}")
        record["archive"] = archive_name(store_build(ninja, build, identity, store, seconds))
    except (OSError, ValueError, Problem) as error:
        record["not_stored"] = str(error)
    append_record(root, record)
    return 0


def install(root: Path, audit: bool) -> Path:
    """Compile the stand-in into `<root>/bin` and put that first on PATH."""
    root = root.resolve()
    directory = root / "bin"
    search = os.pathsep.join(
        entry for entry in os.environ.get("PATH", "").split(os.pathsep) if entry and Path(entry).resolve() != directory
    )
    ninja = shutil.which("ninja", path=search)
    if ninja is None:
        raise SystemExit("skia_ninja: ninja is not on PATH")
    command = [
        sys.executable, str(Path(__file__).resolve()), "run",
        "--root", str(root), "--ninja", os.path.abspath(ninja), *(["--audit"] if audit else []), "--",
    ]
    directory.mkdir(parents=True, exist_ok=True)
    executable = directory / ("ninja.exe" if os.name == "nt" else "ninja")
    subprocess.run(
        ["rustc", "--edition", "2021", "-o", str(executable), str(STAND_IN_SOURCE)],
        env=dict(os.environ, SKIA_NINJA_COMMAND_LINE="\n".join(command)),
        check=True,
    )
    if os.environ.get("GITHUB_PATH"):
        with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8", newline="\n") as path:
            path.write(f"{directory}\n")
    return executable


# --------------------------------------------------------------------------
# The report


def describe(record: dict, store: Path) -> str:
    """One line for a person: what happened to this Skia build, and why."""
    seconds = f"{record['seconds']:.0f} s"
    if record["result"] == "restored":
        manifest = read_manifest(store / record["archive"])
        compiled = manifest["compiled"]
        return (
            f"restored in {seconds}: {len(manifest['libraries'])} libraries that run {compiled['run'] or '(local)'} compiled "
            f"at {compiled['at']} in {compiled['seconds']} s; {len(manifest['inputs'])} input files are unchanged"
        )
    if record["result"] == "audited":
        if record["wrong"]:
            return f"AUDIT FAILED after {seconds}: archive {record['archive']} differs in {', '.join(record['wrong'])}"
        return f"audited in {seconds}: a source build equals archive {record['archive']}"
    line = f"{record['result']} from source in {seconds}, because {'; '.join(record['reasons'])}"
    if "not_stored" in record:
        line += f"; not stored, because {record['not_stored']}"
    return line


def report(root: Path) -> bool:
    """Print what the job's Skia builds did; return whether the store gained an archive.

    A store that gained one is about to be saved, so what this job did not use
    is dropped from it. Otherwise every save would carry all earlier archives.
    """
    log = root / "builds.jsonl"
    records = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()] if log.is_file() else []
    store = root / "store"
    print(f"skia_ninja: {len(records)} Skia builds")
    for record in records:
        print(f"  {describe(record, store)}")
    stored = {record["archive"] for record in records if record["result"] == "compiled" and "archive" in record}
    if stored:
        used = {record["archive"] for record in records if "archive" in record}
        for path in store.glob("*/*"):
            if archive_name(path) not in used:
                shutil.rmtree(path)
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8", newline="\n") as output:
            output.write(f"stored={'true' if stored else 'false'}\n")
    return bool(stored)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    for name, text in (
        ("install", "put the stand-in first on PATH"),
        ("report", "print what this job's Skia builds did"),
        ("run", "what the stand-in runs"),
    ):
        command = commands.add_parser(name, help=text)
        command.add_argument("--root", type=Path, required=True, help="holds store/ (the archives), bin/ and the log")
        if name != "report":
            command.add_argument("--audit", action="store_true", help="compile anyway and compare with the archive")
        if name == "run":
            command.add_argument("--ninja", required=True, help="the real ninja")
            command.add_argument("arguments", nargs=argparse.REMAINDER, help="ninja's own arguments")
    args = parser.parse_args(argv)
    if args.command == "install":
        print(f"skia_ninja: {install(args.root, args.audit)} stands in for ninja")
        return 0
    if args.command == "report":
        report(args.root)
        return 0
    arguments = args.arguments[1:] if args.arguments[:1] == ["--"] else args.arguments
    return run([args.ninja], args.root, args.audit, arguments)


if __name__ == "__main__":
    sys.exit(main())
