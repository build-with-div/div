"""Check the complete Rust release in dependency order. Never publish.

By default Cargo packages and verifies all the sources together. Pass
--archives for a separate static audit of an existing package directory.
That mode cannot prove a package builds.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import tomllib

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing import check_dependency_licences as licences

ROOT = Path(__file__).resolve().parents[2]
SKIA = "0.97.2"
BINDINGS_SHA256 = "e6a38f4d460276ea40588c958396a9de0eec808c679009a5b52afdf6ebf34132"
LIMIT = 10_000_000
INDEX = "registry+https://github.com/rust-lang/crates.io-index"
# Publish the CLI last, when the templates can resolve the framework.
ORDER = (
    "div-geometry", "div-style-derive", "div-style", "div-macros", "div-text",
    "div-dom", "div-svg", "div-canvas", "div-layout", "div-paint",
    "div-compositor", "div-engine", "div-platform", "divui", "div-components", "div-cli",
)


def manifest_problems(name: str, version: str, manifest: dict) -> list[str]:
    """Check Cargo's normalized manifest, including aliases and conditional edges."""
    errors = []
    package = manifest["package"]
    if (package["name"], package["version"]) != (name, version):
        errors.append("package name or version differs from the release")
    if package.get("license") != "Apache-2.0":
        errors.append("missing Div license declaration")
    if "publish" in package and "crates-io" not in (package["publish"] or []):
        errors.append("publication on crates.io is disabled")
    if name == "divui" and manifest.get("lib", {}).get("name") != "div":
        errors.append("the framework must import as div")
    if name == "div-cli" and [b["name"] for b in manifest.get("bin", [])] != ["div"]:
        errors.append("expected one div executable")
    if "patch" in manifest or "replace" in manifest:
        errors.append("dependency overrides in packaged manifest")
    for table in (manifest, *manifest.get("target", {}).values()):
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for key, spec in table.get(section, {}).items():
                dep = spec.get("package", key)
                if any(k in spec for k in ("git", "path", "registry", "registry-index", "workspace")):
                    errors.append(f"{section}.{key} requires an external source or workspace")
                if dep == "skia-safe" and spec.get("version") != "=" + SKIA:
                    errors.append(f"expected skia-safe ={SKIA}")
                if dep.startswith("div-") or dep == "divui":
                    if dep not in ORDER[:ORDER.index(name)]:
                        errors.append(f"{dep} must be in the release before {name}")
                    if spec.get("version") != f"={version}":
                        errors.append(f"{section}.{key} must pin ={version}")
    return errors


def lock_problems(name: str, version: str, lock: dict) -> list[str]:
    errors = []
    roots = []
    for item in lock["package"]:
        dep = item["name"]
        if "source" not in item:
            roots.append((dep, item["version"]))
        elif item["source"] != INDEX or not item.get("checksum"):
            errors.append(f"unexpected source or missing checksum for {dep}")
        if dep in ("skia-bindings", "skia-safe") and item["version"] != SKIA:
            errors.append(f"unexpected version for {dep}")
        if dep == "skia-bindings" and item.get("checksum") != BINDINGS_SHA256:
            errors.append("unexpected skia-bindings checksum")
        if dep in ORDER and item["version"] != version:
            errors.append(f"wrong locked version for {dep}")
    if roots != [(name, version)]:
        errors.append("lock must have only the package itself as a local source")
    return errors


def inspect(archive: Path, name: str, version: str, root: Path) -> list[str]:
    """Inspect bytes from the tarball without extracting them onto the host."""
    errors = []
    if archive.stat().st_size > LIMIT:
        errors.append(f"compressed archive exceeds {LIMIT} bytes")
    with tarfile.open(archive, "r:gz") as source:
        prefix = f"{name}-{version}/"
        files = {}
        for entry in source:
            if not entry.isfile() or not entry.name.startswith(prefix) or entry.name in files:
                raise ValueError(f"unexpected archive entry {entry.name}")
            if ".." in entry.name.split("/") or "\\" in entry.name:
                raise ValueError(f"invalid path {entry.name}")
            if name == "div-text" and entry.name.endswith("/NotoColorEmoji.ttf"):
                errors.append("the checkout-only emoji fixture was packaged")
            files[entry.name] = entry

        def read(path: str) -> bytes:
            return source.extractfile(files[prefix + path]).read()

        errors += manifest_problems(name, version, tomllib.loads(read("Cargo.toml").decode()))
        errors += lock_problems(name, version, tomllib.loads(read("Cargo.lock").decode()))
        for path in ("LICENSE", "NOTICE", "THIRD_PARTY.md"):
            own = root / "crates" / name / path
            expected = own if path == "THIRD_PARTY.md" else root / path
            if path == "THIRD_PARTY.md" and not own.exists():
                continue
            if prefix + path not in files or read(path).replace(b"\r\n", b"\n") != expected.read_bytes().replace(b"\r\n", b"\n"):
                errors.append(f"missing or stale {path}")
    return errors


def audit(directory: Path, root: Path = ROOT) -> list[str]:
    version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    errors = []
    for name in ORDER:
        archive = directory / f"{name}-{version}.crate"
        try:
            issues = inspect(archive, name, version, root)
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            print(f"{digest}  {archive.name}  ({archive.stat().st_size:,} bytes)")
        except (OSError, tarfile.TarError, KeyError, ValueError) as error:
            issues = [str(error)]
        errors.extend(f"{name}: {problem}" for problem in issues)
    return errors


def registry_manifest(text: str, *, comparison: bool = False) -> str:
    """Keep the checkout's shared metadata and dependencies, without overrides."""
    members = ["crates/" + name for name in ORDER]
    if comparison:
        members.append("tests/fidelity/pixel-compare")
    manifest = tomllib.loads(text)
    workspace = manifest["workspace"]
    if not set(members) <= set(workspace["members"]):
        raise ValueError("release members differ from the workspace")
    # Refuse to silently drop a new workspace setting when editing the two
    # arrays/tables. tomllib has no writer, so verify the resulting document.
    before, marker, rest = text.partition("[patch.crates-io]")
    if not marker or any(line.lstrip().startswith("[") for line in rest.splitlines()):
        raise ValueError("expected the checkout overrides to be the last table")
    version = workspace["dependencies"]["skia-safe"]
    updated = before[:before.index("members = [")] + "members = " + json.dumps(members, indent=4)
    updated += before[before.index("]", before.index("members = [")) + 1:]
    updated = updated.replace(f'skia-safe = "{version}"', f'skia-safe = "={SKIA}"')
    workspace["members"] = members
    workspace["dependencies"]["skia-safe"] = "=" + SKIA
    expected = {"workspace": workspace}
    if "profile" in manifest:
        expected["profile"] = manifest["profile"]
    if tomllib.loads(updated) != expected:
        raise ValueError("unexpected changes in the registry workspace")
    return updated.rstrip() + "\n"


def stage(dest: Path, *, comparison: bool = False) -> None:
    """Export the committed inputs only. Never edit the developer checkout."""
    files = ["Cargo.toml", "Cargo.lock", "LICENSE", "NOTICE", *("crates/" + name for name in ORDER)]
    if comparison:
        files.append("tests/fidelity/pixel-compare")
    if subprocess.check_output(["git", "status", "--porcelain", "--", *files], cwd=ROOT):
        raise ValueError("commit package changes before staging HEAD")
    dest.mkdir(parents=True, exist_ok=False)
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    print(f"Exporting {commit} to {dest}", flush=True)
    with subprocess.Popen(["git", "archive", "--format=tar", commit, *files],
                          cwd=ROOT, stdout=subprocess.PIPE) as task:
        with tarfile.open(fileobj=task.stdout, mode="r|") as archive:
            archive.extractall(dest, filter="data")
        if task.wait():
            raise ValueError("git archive failed")
    # Let standalone builds in this export follow the same route as the
    # published CLI, without copying the checkout's Git-only Skia lock.
    (dest / ".div-registry-stage").write_text(commit + "\n", encoding="utf-8", newline="\n")
    root = dest / "Cargo.toml"
    root.write_text(registry_manifest(root.read_text(encoding="utf-8"), comparison=comparison),
                    encoding="utf-8", newline="\n")
    for name in ORDER:
        for notice in ("LICENSE", "NOTICE"):
            shutil.copyfile(dest / notice, dest / "crates" / name / notice)


def check_dependencies(source: Path) -> None:
    """Apply the project's declared-license policy to the registry resolution."""
    data = licences.load_data(ROOT / licences.DATA)
    approved = {(e.name, e.version, e.licence) for e in data.exceptions
                if e.ecosystem == "cargo" and e.status == "approved"}
    packages = licences.cargo_packages(source, "Cargo.toml", offline=True)
    for item in packages:
        if not licences.licence_ok(item.licence) and (item.name, item.version, item.licence or "NONE") not in approved:
            raise ValueError(f"unreviewed licence {item.licence} for {item.label()}")
    print(f"Checked declared licenses of {len(packages)} dependencies. Native notices are separate.")


def package(source: Path, target: Path, *, verify: bool = True) -> None:
    """Refresh the checkout lock for the changed sources once, then freeze it."""
    env = dict(os.environ, GIT_CEILING_DIRECTORIES=str(source.parent), CARGO_TARGET_DIR=str(target))
    subprocess.run(["cargo", "metadata", "--format-version", "1", "--all-features"],
                   cwd=source, env=env, check=True, stdout=subprocess.DEVNULL)
    check_dependencies(source)
    packages = [arg for name in ORDER for arg in ("-p", name)]
    flags = [] if verify else ["--no-verify"]
    subprocess.run(["cargo", "package", "--locked", *flags, *packages], cwd=source, env=env, check=True)
    errors = audit(target / "package", source)
    if errors:
        raise ValueError("\n".join(errors))
    print(f"Checked {len(ORDER)} Rust package archives.", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--archives", type=Path, help="inspect existing .crate files without building")
    modes.add_argument("--stage", type=Path, help="export the sources into a new directory only")
    args = parser.parse_args()
    if args.archives:
        print("Static archive checks only. No build verification.")
        errors = audit(args.archives)
        if errors:
            raise SystemExit("\n".join(errors))
    elif args.stage:
        stage(args.stage.resolve())
    else:
        (ROOT / "out").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / "out", prefix="registry-") as directory:
            work = Path(directory)
            stage(work / "source")
            package(work / "source", work / "target")


if __name__ == "__main__":
    main()
