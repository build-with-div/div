#!/usr/bin/env python3
"""Make the finished Skia archives that new projects install, and their lock.

`div` downloads one of these archives instead of compiling Skia
(crates/div-cli/src/archive.rs, docs/skia-archives.md). An archive depends on
rust-skia's commit, Div's options for Skia and the compilers, not on Div's own
commit. It holds what a build of Skia leaves in its output folder: the static
libraries, `bindings.rs` and the licence texts of all of it.

`flags`  prints SKIA_GN_ARGS for the active Rust host, for native workspace builds.
`build`  compiles Skia as a new project does, in a project of `div new`, so the
         options, the features and the optimization level are a user's. It packs
         the result with a manifest. This is for `.github/workflows/skia-archives.yml`.
`lock`   writes `skia-archives.lock` from the archives of a run. The files are
         hashed here; the hashes in the manifests must agree.
`unlock` writes a lock without hashes, for the time between a change of Skia or
         its options and the next archives: `div` then compiles Skia.
`try`    makes a project with the archives of a run and draws its first frame,
         without Ninja, clang or Python in reach.
"""

from __future__ import annotations

import argparse
import functools
import hashlib
import http.server
import json
import os
import platform
import re
import subprocess
import sys
import tarfile
import threading
import time
import tomllib
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import native_target, skia_prebuilt  # noqa: E402
from tools.release import demo_notices, package_demos  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
LOCK = ROOT / "skia-archives.lock"
RELEASES = "https://github.com/build-with-div/div/releases/download"
TEMPLATES = ("minimal", "default", "shadcn")
MACOS = "aarch64-apple-darwin"
TARGETS = {native_target.target(system, arch): system for system, arch in native_target.HOSTS}
# How rust-skia ends the name of the archive for the Skia features Div uses.
SUFFIXES = {"windows": "jpegd-jpege-pdf-vulkan", "linux": "ftwoff2-jpegd-jpege-pdf-vulkan", "macos": "jpegd-jpege-metal-pdf"}
# What an archive needs at least, by the name in the lock: the C library, the C++ toolset or the system.
NEEDS = {"windows": "msvc", "linux": "glibc", "macos": "macos"}
EXE = ".exe" if os.name == "nt" else ""
FOLDER = "skia-binaries"  # rust-skia unpacks a folder of this name.
NOTICES = "THIRD-PARTY-NOTICES.txt"
# Variables that would choose a Skia for the project instead of `div`.
OWN_SKIA = ("FORCE_SKIA_BUILD", "FORCE_SKIA_BINARIES_DOWNLOAD", "SKIA_BINARIES_URL", "SKIA_GN_ARGS", "SKIA_NINJA_COMMAND",
            "SKIA_SOURCE_DIR", "SKIA_LIBRARY_SEARCH_PATH", "CC", "CXX", "CLANGCC", "CLANGCXX", "DIV_SKIA_LOCK")


class ArchiveError(Exception):
    """A message for the person who runs this."""


def rust_skia() -> str:
    return skia_prebuilt.rust_skia_rev((ROOT / "Cargo.lock").read_text(encoding="utf-8"))


def key_of(target: str, revision: str) -> str:
    """rust-skia's name for the Skia that Div's features ask for: half of its commit, the target and the features."""
    if target not in TARGETS:
        raise ArchiveError(f"there are no archives for {target}")
    return f"{revision[:20]}-{target}-{SUFFIXES[TARGETS[target]]}"


def rust_host() -> str:
    text = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    return next(line.split(": ")[1] for line in text.splitlines() if line.startswith("host: "))


def host() -> str:
    target = rust_host()
    if target not in TARGETS:
        raise ArchiveError(f"there are no archives for {target}")
    return target


def project_env(**more: str) -> dict[str, str]:
    """This environment without what would choose Skia for a project."""
    env = {name: value for name, value in os.environ.items() if name.upper() not in OWN_SKIA}
    return {**env, **more}


def new_project(div: Path, template: str, folder: Path, env: dict[str, str]) -> Path:
    command = [str(div), "new", "archive-app", "--template", template, "--framework-path", str(ROOT), "--path", str(folder)]
    print("+", " ".join(command), flush=True)
    subprocess.run(command, env=env, check=True)
    return folder


def features_on(target: str, features: list[str]) -> list[str]:
    """What Skia has of these features on a system. Cargo's metadata also list Metal, which Div asks for on macOS, for the
    others. `div` leaves it out as well (`exists_on` in crates/div-cli/src/skia_route.rs)."""
    return sorted(feature for feature in features if feature != "metal" or target == MACOS)


def skia_package(project: Path, env: dict[str, str]) -> tuple[list[str], Path]:
    """The features of `skia-bindings` in a project, and its folder."""
    target = host()
    # Like package_demos.py, build the examples with their desktop feature.
    # The workspace defaults to headless, which does not need Vulkan.
    desktop = ["--features", TARGETS[target]] if project == ROOT else []
    text = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", target, *desktop],
        cwd=project, env=env, capture_output=True, text=True, encoding="utf-8", check=True).stdout
    metadata = json.loads(text)
    package = next(entry for entry in metadata["packages"] if entry["name"] == "skia-bindings")
    node = next(entry for entry in metadata["resolve"]["nodes"] if entry["id"] == package["id"])
    return features_on(target, node["features"]), Path(package["manifest_path"]).parent


# --------------------------------------------------------------------------
# build
# --------------------------------------------------------------------------


def requested_key(project: Path, target: Path, env: dict[str, str]) -> str:
    """The archive that rust-skia asks for in this project, from its own mouth."""
    config = project / ".cargo/config.toml"
    kept = config.read_text(encoding="utf-8")
    print("asking rust-skia which archive it wants; its build script fails on purpose:", flush=True)
    config.write_text("[env]\nFORCE_SKIA_BINARIES_DOWNLOAD = '1'\nSKIA_BINARIES_URL = 'file://no-such-folder/{key}'\n", encoding="utf-8")
    try:
        result = skia_prebuilt.run_cargo(["build", "--package", "skia-bindings", "--target-dir", str(target)], env, project)
    finally:
        config.write_text(kept, encoding="utf-8")
    match = skia_prebuilt.TRYING.search(result.stdout + result.stderr)
    if not match:
        raise ArchiveError("rust-skia did not say which archive it wants")
    return match.group(2)


def flags(_: argparse.Namespace) -> None:
    print(gn_args(host()))


def flags_in(options: str) -> list[str]:
    return re.findall(r'"([^"]*)"', options)


def ninja_says(skia: Path, *tool: str) -> str:
    return subprocess.run(["ninja", "-C", str(skia), "-t", *tool], capture_output=True, text=True, encoding="utf-8", check=True).stdout


def check_options(commands: str, options: str, target: str) -> int:
    """Every compiler command of Skia itself in `ninja -t commands` has the project's options.

    Off Windows the optimization level is the one that its Cargo.toml gives in
    every profile, and Div's after it. Returns how many commands there are.
    """
    wanted, count = flags_in(options), 0
    for command in commands.splitlines():
        words = command.replace('"', " ").split()
        if "-DSKIA_IMPLEMENTATION=1" not in words:
            continue
        count += 1
        missing = [flag for flag in wanted if flag not in words]
        if missing:
            raise ArchiveError(f"Skia was compiled without {missing}: {command}")
        levels = [word for word in words if re.fullmatch(r"-O\w", word)]
        if target.startswith("aarch64-") and "-msse3" in words:
            raise ArchiveError(f"ARM64 Skia was compiled with -msse3: {command}")
        if TARGETS.get(target) != "windows" and (set(levels[:-1]), levels[-1:]) != ({"-O3"}, ["-O2"]):
            raise ArchiveError(f"Skia's optimization flags are {levels}, not Cargo's -O3 and Div's -O2 after it: {command}")
    if not count:
        raise ArchiveError("Ninja names no compiler command of Skia")
    return count


def longest_header(deps: str) -> str:
    """Of the files in `ninja -t deps`, the one with the longest path in Skia's folder."""
    paths = [match[1] for line in deps.splitlines() if line.startswith("    ")
             if (match := re.search(r"/skia-bindings(?:-\d+\.\d+\.\d+)?/skia/(.+)$", line.strip().replace("\\", "/")))]
    return max(paths, key=len, default="")


def check_path_length(skia: Path, source: Path) -> None:
    """`div` refuses a folder on Windows by the longest path in this build (crates/div-cli/src/path_length.rs)."""
    known = int(re.search(r"const HEADER: usize = (\d+);", source.read_text(encoding="utf-8")).group(1))
    longest = longest_header(ninja_says(skia, "deps"))
    if not longest or len(longest) > known:
        raise ArchiveError(f"the longest path in Skia's build is {longest or 'unknown'}; correct HEADER in {source.name}")
    print(f"the longest path in Skia's folder: {longest} ({len(longest)} characters)", flush=True)


def compiled_files(skia: Path) -> list[Path]:
    """The libraries and the bindings in Skia's output folder."""
    files = sorted(path for path in skia.iterdir() if path.suffix in (".a", ".lib"))
    names = {path.stem.removeprefix("lib") for path in files}
    if not {"skia", "skia-bindings"} <= names or not (skia / "bindings.rs").is_file():
        raise ArchiveError(f"{skia} is not the output of a finished build of Skia")
    if "skparagraph" in names:
        raise ArchiveError(f"the Skia in {skia} has ICU, which Div does not use")
    return [*files, skia / "bindings.rs"]


def notices(skia: Path, licence: str, target: str) -> str:
    """The licence texts of everything in the archive, as the demo programs and `div build` give them."""
    components = [
        *demo_notices.skia_components(skia, ROOT),
        demo_notices.Component(name="rust-skia", licence="MIT", source="https://github.com/rust-skia/rust-skia",
                               remark="The bindings.", texts=[("LICENSE", licence)]),
    ]
    text = demo_notices.render(f"the finished Skia of Div for {target}", components)
    return text.replace("These programs contain", "The libraries in this archive contain", 1)


def archive_name(manifest: dict) -> str:
    target, revision = manifest["target"], manifest["rust_skia"]
    if "skia_bindings" in manifest:
        # The registry build reports its own feature suffix. The clean
        # consumer must independently request and install this exact key.
        key = manifest["key"]
        prefix = f"{revision[:20]}-{target}-"
        if not key.startswith(prefix) or not re.fullmatch(r"[a-z0-9_-]+", key):
            raise ArchiveError(f"unexpected registry archive key {key}")
    else:
        key = key_of(target, revision)
    return f"skia-binaries-{key}.tar.gz"


def pack(skia: Path, licence: str, about: dict, out: Path, *, notice_text: str | None = None) -> Path:
    """The archive and its manifest. The same files give the same archive."""
    files = {path.name: path.read_bytes() for path in compiled_files(skia)}
    files[NOTICES] = (notice_text or notices(skia, licence, about["target"])).encode()
    out.mkdir(parents=True, exist_ok=True)
    archive = out / archive_name(about)
    package_demos.write_archive(archive, FOLDER, files, set(), 0)
    manifest = {
        **about,
        "archive": archive.name,
        "files": {name: hashlib.sha256(data).hexdigest() for name, data in sorted(files.items())},
    }
    archive.with_name(archive.name + ".json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"{archive.name}: {archive.stat().st_size:,} bytes, {len(files)} files", flush=True)
    return archive


def oldest_macos() -> str:
    """The first macOS that Div's apps run on, which is also in the options of `div` (crates/div-cli/src/skia.rs)."""
    job = (ROOT / ".github/workflows/macos.yml").read_text(encoding="utf-8")
    return re.search(r'^ +MACOSX_DEPLOYMENT_TARGET: "(\d+\.\d+)"$', job, re.M).group(1)


def check_oldest_macos(skia: Path, oldest: str) -> None:
    """Every object in Skia's libraries is for that macOS. One for a later system can call what earlier ones lack."""
    for library in sorted(skia.glob("*.a")):
        text = subprocess.run(["otool", "-l", str(library)], capture_output=True, text=True, check=True).stdout
        found = set(re.findall(r"^ +minos (\S+)$", text, re.M))
        if found - {oldest}:
            raise ArchiveError(f"{library.name} was compiled for macOS {', '.join(sorted(found))}, not {oldest}")


def libraries_here(target: str) -> dict[str, str]:
    """The C++ library Skia is compiled against, or the macOS. A program with it needs that version or a later one."""
    if TARGETS[target] == "macos":
        return {"macos": oldest_macos()}
    if TARGETS[target] == "linux":
        name, version = platform.libc_ver()
        if name != "glibc":
            raise ArchiveError(f"the C library is {name or 'unknown'}, not glibc")
        return {"glibc": version}
    version = os.environ.get("VCToolsVersion", "")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ArchiveError("VCToolsVersion has to name the MSVC toolset that Skia is compiled with")
    return {"msvc": ".".join(version.split(".")[:2])}


def build(args: argparse.Namespace) -> None:
    target, revision = host(), rust_skia()
    work = args.work.resolve()
    # Sources that are already here, for a machine without a network, and a Ninja that takes fewer jobs.
    local = {name: os.environ[name] for name in ("SKIA_SOURCE_DIR", "SKIA_NINJA_COMMAND") if os.environ.get(name)}
    env = project_env(FORCE_SKIA_BUILD="1")
    projects = {name: new_project(args.div.resolve(), name, work / name, env) for name in TEMPLATES}
    env.pop("FORCE_SKIA_BUILD")
    wanted = {name: skia_package(project, env)[0] for name, project in projects.items()}
    wanted["examples"] = skia_package(ROOT, env)[0]
    features = wanted[TEMPLATES[0]]
    if any(other != features for other in wanted.values()):
        raise ArchiveError(f"the templates and examples need more than one Skia: {wanted}")

    project = projects[TEMPLATES[0]]
    options = tomllib.loads((project / ".cargo/config.toml").read_text(encoding="utf-8"))["env"]["SKIA_GN_ARGS"]
    if options != gn_args(target):
        raise ArchiveError(f"the project's Skia options differ from CI for {target}")
    compiled = work / "t"
    key = requested_key(project, compiled, env)
    if key != key_of(target, revision):
        raise ArchiveError(f"rust-skia asks for {key}, expected {key_of(target, revision)}")
    print(f"compiling Skia for {key}", flush=True)
    result = skia_prebuilt.run_cargo(["build", "--package", "skia-bindings", "--target-dir", str(compiled)], {**env, **local}, project)
    if result.returncode:
        raise ArchiveError("Skia did not compile; see above")
    skia = skia_prebuilt.skia_out_dir(result.stdout)
    print(f"{check_options(ninja_says(skia, 'commands', 'skia'), options, target)} compiler commands have Div's options", flush=True)
    check_path_length(skia, ROOT / "crates/div-cli/src/path_length.rs")
    if TARGETS[target] == "macos":
        check_oldest_macos(skia, oldest_macos())
    licence = (skia_package(project, env)[1].parent / "LICENSE").read_text(encoding="utf-8")
    commit = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    pack(skia, licence, {
        "target": target,
        "rust_skia": revision,
        "features": features,
        "gn_args": options,
        "compiler": skia_prebuilt.compiler_identity(),
        **libraries_here(target),
        "image": " ".join(os.environ.get(name, "") for name in skia_prebuilt.RUNNER_IMAGE_VARS).strip(),
        "div": commit,
    }, args.out)


# --------------------------------------------------------------------------
# lock
# --------------------------------------------------------------------------


def lock_text(entries: list[dict], revision: str) -> str:
    entries = sorted(entries, key=lambda entry: entry["target"])
    return json.dumps({
        "about": "The finished Skia that `div` installs, by system. Written by tools/release/skia_archives.py; see docs/skia-archives.md.",
        "rust_skia": revision,
        "archives": entries,
    }, indent=2) + "\n"


def release_tag(revision: str, number: int) -> str:
    return f"skia-{revision[:12]}-{number}"


def read_run(folder: Path) -> list[tuple[Path, dict]]:
    """Each archive in the artifacts of a run, with its manifest, after a look inside."""
    found = []
    for path in sorted(folder.rglob("skia-binaries-*.tar.gz.json")):
        manifest = json.loads(path.read_text(encoding="utf-8"))
        archive = path.with_name(manifest["archive"])
        if archive.name != archive_name(manifest):
            raise ArchiveError(f"{archive.name} is not the name of the archive for {manifest['target']}")
        with tarfile.open(archive) as tar:
            inside = {}
            for member in tar:
                folder_name, _, name = member.name.partition("/")
                if (not member.isfile() or folder_name != FOLDER or not name or "/" in name or "\\" in name
                        or name in inside or name in {".", ".."}):
                    raise ArchiveError(f"{archive.name} has something else in it: {member.name}")
                inside[name] = hashlib.sha256(tar.extractfile(member).read()).hexdigest()
        if inside != manifest["files"] or NOTICES not in inside:
            raise ArchiveError(f"{archive.name} does not hold the files that its manifest lists")
        found.append((archive, manifest))
    return found


def entry_of(archive: Path, manifest: dict, address: str) -> dict:
    library = NEEDS[TARGETS[manifest["target"]]]
    return {
        "target": manifest["target"],
        "url": address,
        "sha256": skia_prebuilt.sha256_file(archive),
        "bytes": archive.stat().st_size,
        "features": manifest["features"],
        "gn_args_sha256": hashlib.sha256(manifest["gn_args"].encode()).hexdigest(),
        "compiler": manifest["compiler"],
        library: manifest[library],
    }


def locked_run(folder: Path, base: str) -> str:
    """The lock for the archives of a run, each at `base`/<its name>."""
    run, revision = read_run(folder), rust_skia()
    targets = sorted(manifest["target"] for _, manifest in run)
    if targets != sorted(TARGETS):
        raise ArchiveError(f"{folder} has archives for {targets or 'nothing'}; needed are {sorted(TARGETS)}")
    for _, manifest in run:
        if manifest["rust_skia"] != revision:
            raise ArchiveError(f"the archive for {manifest['target']} is of rust-skia {manifest['rust_skia']}, Cargo.lock pins {revision}")
        if manifest["gn_args"] != gn_args(manifest["target"]):
            raise ArchiveError(f"the archive's Skia options differ from CI for {manifest['target']}")
    return lock_text([entry_of(archive, manifest, f"{base}/{archive.name}") for archive, manifest in run], revision)


def write_lock(text: str, path: Path) -> None:
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {path}")


def lock(args: argparse.Namespace) -> None:
    tag = release_tag(rust_skia(), args.number)
    write_lock(locked_run(args.artifacts, f"{RELEASES}/{tag}"), args.lock)
    print(f"The archives go into a release with the tag {tag}. Until it is public, `div` cannot download them.")


def unlock(args: argparse.Namespace) -> None:
    """A lock for archives that are still to be made. The options come from the crate `div` is made of."""
    revision = rust_skia()
    tag = release_tag(revision, args.number)
    old = json.loads(args.lock.read_text(encoding="utf-8")) if args.lock.is_file() else {"archives": []}
    features = {entry["target"]: entry["features"] for entry in old["archives"]}
    for target in TARGETS.keys() - features.keys():
        if target != rust_host():
            raise ArchiveError(f"{args.lock} has nothing about {target}: run this once on such a machine")
        features[target] = skia_package(ROOT, project_env())[0]
    entries = [{
        "target": target,
        "url": f"{RELEASES}/{tag}/skia-binaries-{key_of(target, revision)}.tar.gz",
        "sha256": None,
        "bytes": None,
        "features": features[target],
        "gn_args_sha256": hashlib.sha256(gn_args(target).encode()).hexdigest(),
        "compiler": None,
        NEEDS[system]: None,
    } for target, system in TARGETS.items()]
    write_lock(lock_text(entries, revision), args.lock)


def gn_args(target: str) -> str:
    """Div's options for Skia, as CI's jobs have them; the tests of div-cli hold the crate's to these."""
    if target == MACOS:
        job = (ROOT / ".github/workflows/macos.yml").read_text(encoding="utf-8")
    else:
        workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        job = workflow[workflow.index("\n  windows-msvc:\n" if TARGETS[target] == "windows" else "\n  rust-parity:\n"):]
    lines = job[job.index("SKIA_GN_ARGS: >-\n"):].splitlines()[1:]
    folded = []
    for line in lines:
        if not line.startswith("        "):
            break
        folded.append(line.strip())
    options = " ".join(folded)
    # div-cli's skia/arm.rs checks this relation and both ARM64 CI profiles.
    return options.replace('"-msse3", ', "") if target.startswith("aarch64-") else options


# --------------------------------------------------------------------------
# try
# --------------------------------------------------------------------------


def without_skia_tools(env: dict[str, str], empty: Path) -> dict[str, str]:
    """`env` without the folders of PATH that hold Ninja, clang or Python. On Linux everything is in one folder: use a
    system without the tools there. On a Mac Apple's clang links every Rust program, so only Ninja has to go."""
    if sys.platform == "darwin":
        kept = [folder for folder in env["PATH"].split(os.pathsep) if folder and not (Path(folder) / "ninja").is_file()]
        return {**env, "PATH": os.pathsep.join(kept)}
    if os.name != "nt":
        return env
    empty.mkdir(parents=True, exist_ok=True)
    tools = ("ninja.exe", "clang.exe", "clang-cl.exe", "libclang.dll", "python.exe", "python3.exe")
    path = next(value for name, value in env.items() if name.upper() == "PATH")
    kept = [folder for folder in path.split(os.pathsep) if folder and not any((Path(folder) / tool).is_file() for tool in tools)]
    env = {name: value for name, value in env.items() if name.upper() != "PATH"}
    # rust-skia and `div` look here before the folder where LLVM installs itself.
    return {**env, "PATH": os.pathsep.join(kept), "LLVM_HOME": str(empty), "LIBCLANG_PATH": str(empty)}


def serve(folder: Path) -> tuple[http.server.ThreadingHTTPServer, list[dict]]:
    """A server for this machine only, and what it is asked."""
    requests: list[dict] = []

    class Handler(http.server.SimpleHTTPRequestHandler):
        def do_GET(self):
            requests.append({"path": self.path, "headers": dict(self.headers)})
            super().do_GET()

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Handler, directory=str(folder)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, requests


def try_out(args: argparse.Namespace) -> None:
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    target = host()
    found = [(archive, manifest) for archive, manifest in read_run(args.artifacts) if manifest["target"] == target]
    if len(found) != 1:
        raise ArchiveError(f"{args.artifacts} has {len(found)} archives for {target}")
    archive, manifest = found[0]
    server, requests = serve(archive.parent)
    address = f"http://127.0.0.1:{server.server_port}/{archive.name}"
    lock_file = work / "skia-archives.lock"
    write_lock(lock_text([entry_of(archive, manifest, address)], manifest["rust_skia"]), lock_file)

    env = without_skia_tools(project_env(DIV_SKIA_LOCK=str(lock_file)), work / "empty")
    div, project = args.div.resolve(), work / "app"
    if args.jobs:
        env["CARGO_BUILD_JOBS"] = str(args.jobs)
    env["CARGO_TARGET_DIR"] = str(work / "app-target")
    subprocess.run([str(div), "doctor"], cwd=work, env=env, check=True)
    started = time.monotonic()
    new_project(div, args.template, project, env)
    created = time.monotonic()
    config = (project / ".cargo/config.toml").read_text(encoding="utf-8")
    if "FORCE_SKIA_BINARIES_DOWNLOAD = '1'" not in config:
        raise ArchiveError("the project does not use the archive; see above")
    picture = work / "first-frame.png"
    # A plain `cargo run`, as a user without `div dev` has it.
    subprocess.run(["cargo", "run"], cwd=project, env={**env, "DIV_RENDER_PNG": str(picture)}, check=True)
    shown = time.monotonic()
    from tools.framework.check_install_flow import check_picture
    look = check_picture(picture.read_bytes())
    runs = skia_prebuilt.skia_runs_since(work / "app-target", 0)
    if len(runs) != 1:
        raise ArchiveError(f"expected one rust-skia installation, found {len(runs)} logs")
    installed, log = runs[0]
    if skia_prebuilt.INSTALLED not in log or "FULL BUILD" in log:
        raise ArchiveError("rust-skia did not install the archive")
    for name, digest in manifest["files"].items():
        if skia_prebuilt.sha256_file(installed / name) != digest:
            raise ArchiveError(f"the installed {name} is not the archive's")
    already = time.monotonic()
    if args.release:
        subprocess.run([str(div), "build", "--folder", "app"], cwd=project, env=env, check=True)
        text = (project / "dist/app" / NOTICES).read_text(encoding="utf-8")
        for component in demo_notices.skia_components(installed, ROOT):
            if component.name not in text:
                raise ArchiveError(f"the app's notices do not name {component.name}")
        released = work / "first-frame-release.png"
        program = "archive_app.app/Contents/MacOS/archive_app" if TARGETS[target] == "macos" else f"archive_app{EXE}"
        subprocess.run([str(project / "dist/app" / program)], cwd=work, env={**env, "DIV_RENDER_PNG": str(released)}, check=True)
        if released.read_bytes() != picture.read_bytes():
            raise ArchiveError("the dev and the release build draw different first frames")
    server.shutdown()
    report = {
        "target": target,
        "template": args.template,
        "new_seconds": round(created - started, 1),
        "first_run_seconds": round(shown - created, 1),
        "release_seconds": round(time.monotonic() - already, 1) if args.release else None,
        "jobs": args.jobs,
        "cpus": os.cpu_count(),
        "picture": look,
        "requests": requests,
    }
    print(json.dumps(report, indent=2))
    if args.report:
        args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("flags", help="print SKIA_GN_ARGS for the active Rust host")
    one.set_defaults(run=flags)
    one = commands.add_parser("build", help="compile Skia as a new project does and pack it")
    one.add_argument("--div", type=Path, required=True, help="the `div` program")
    one.add_argument("--work", type=Path, required=True, help="a new folder for the projects and the build; a short path on Windows")
    one.add_argument("--out", type=Path, required=True, help="where the archive and its manifest go")
    one.set_defaults(run=build)
    one = commands.add_parser("lock", help="write the lock from the artifacts of a run")
    one.add_argument("artifacts", type=Path, help="the folder with the downloaded artifacts")
    one.add_argument("--number", type=int, required=True, help="which release of this Skia: 1, then 2 if a compiler or an option changed")
    one.add_argument("--lock", type=Path, default=LOCK)
    one.set_defaults(run=lock)
    one = commands.add_parser("unlock", help="write a lock without hashes")
    one.add_argument("--number", type=int, required=True, help="the number the next archives get")
    one.add_argument("--lock", type=Path, default=LOCK)
    one.set_defaults(run=unlock)
    one = commands.add_parser("try", help="build an app with the archives of a run")
    one.add_argument("artifacts", type=Path, help="the folder with the artifacts")
    one.add_argument("--div", type=Path, required=True, help="the `div` program")
    one.add_argument("--work", type=Path, required=True, help="a new folder")
    one.add_argument("--template", choices=TEMPLATES, default="minimal")
    one.add_argument("--jobs", type=int, help="how many jobs Cargo may run")
    one.add_argument("--release", action="store_true", help="also run `div build`")
    one.add_argument("--report", type=Path, help="write a JSON report here")
    one.set_defaults(run=try_out)
    args = parser.parse_args(argv)
    try:
        args.run(args)
    except (ArchiveError, demo_notices.NoticeError, subprocess.CalledProcessError, OSError, tarfile.TarError, ValueError) as error:
        print(f"skia_archives: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
