"""Assemble the reviewed download metadata. Never sign, publish or edit the checkout.

First give this command the producer archives and the consumer reports.
Review the resulting lock, then embed it in div-cli and build the final CLI
on each platform. With --cli, also generate the website manifest from the
final bytes. Never use a manifest made before signing an archive.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tomllib
import zipfile

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.release import registry_native as reg


def description(file: Path) -> dict:
    return {"name": file.name, "bytes": file.stat().st_size,
            "sha256": reg.skia_prebuilt.sha256_file(file)}


def cli_file(folder: Path, target: str, version: str) -> tuple[Path, str]:
    system, _ = reg.TARGETS[target]
    stem = f"div-{version}-{target}"
    path, = folder.rglob(stem + (".tar.gz" if system == "linux" else ".zip"))
    exe = "div.exe" if system == "windows" else "div"
    names = [f"{stem}/{name}" for name in ("build.json", exe, "THIRD-PARTY-NOTICES.txt", "LICENSE", "README.md")]
    if system == "linux":
        with tarfile.open(path, "r:gz") as packed:
            if sorted(packed.getnames()) != sorted(names) or not all(m.isfile() for m in packed):
                raise ValueError(f"unexpected archive contents in {path}")
            if not packed.getmember(names[1]).mode & 0o111:
                raise ValueError(f"CLI is not executable in {path}")
            files = [packed.extractfile(n).read() for n in names]
    else:
        with zipfile.ZipFile(path) as packed:
            if sorted(packed.namelist()) != sorted(names):
                raise ValueError(f"unexpected archive contents in {path}")
            files = [packed.read(n) for n in names]
    meta = json.loads(files[0])
    if (meta["target"], meta["version"]) != (target, version) or not all(files):
        raise ValueError(f"incomplete or mislabeled CLI for {target}")
    reg.package_cli.verify_binary(files[1], target)
    if meta["binary_sha256"] != hashlib.sha256(files[1]).hexdigest():
        raise ValueError(f"build.json must identify the final executable in {path}")
    return path, meta["commit"]


def assemble(artifacts: Path, reports: Path, cli: Path | None, out: Path) -> None:
    version = tomllib.loads((reg.ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    archives = reg.native.read_run(artifacts)
    lock = reg.lock_data(archives, f"https://div.build/downloads/{version}", set(reg.TARGETS))
    if len({meta["div"] for _, meta in archives}) != 1:
        raise ValueError("mixed native producer revisions")
    results = []
    commits = set()
    for archive, meta in archives:
        target = meta["target"]
        file, = reports.rglob(target + ".json")
        checks = json.loads(file.read_bytes())
        skia = description(archive)
        if ((checks["target"], checks["commit"], checks["sha256"]) != (target, meta["div"], skia["sha256"])
                or checks["installs"] < 2 or checks["downloads"] < 1
                or set(checks["frames"]) != set(reg.native.TEMPLATES)
                or not all(re.fullmatch(r"[0-9a-f]{64}", f["sha256"]) for f in checks["frames"].values())):
            raise ValueError(f"missing matching installation checks for {target}")
        if cli:
            path, commit = cli_file(cli, target, version)
            commits.add(commit)
            results.append(dict(target=target, cli=description(path), skia=skia))
    if cli:
        if len(commits) != 1:
            raise ValueError("mixed CLI revisions")
        embedded = json.loads((reg.ROOT / "crates/div-cli/skia-archives.lock").read_bytes())
        if lock != embedded:
            raise ValueError("the checkout CLI does not embed this native lock")
        commit, = commits
        if not re.fullmatch("[0-9a-f]{40}", commit):
            raise ValueError("invalid CLI commit")
        source = subprocess.check_output(["git", "show", f"{commit}:crates/div-cli/skia-archives.lock"], cwd=reg.ROOT)
        if json.loads(source) != lock:
            raise ValueError("the CLI build revision does not embed this native lock")
    out.mkdir(parents=True, exist_ok=False)
    (out / "skia-archives.lock").write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8", newline="\n")
    if cli:
        results.sort(key=lambda row: row["target"])
        (out / "downloads.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", required=True, type=Path)
    parser.add_argument("--reports", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--cli", type=Path)
    args = parser.parse_args()
    assemble(args.artifacts, args.reports, args.cli, args.out)
