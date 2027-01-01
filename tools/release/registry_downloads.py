"""Generate the optional Skia lock and site manifest from five verified Cargo installs.

Review both files together before putting them in the CLI crate and website.
This command does not modify the checkout or publish anything.
"""
from __future__ import annotations

import argparse
import json
import shutil
from pathlib import Path
import re
import sys

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.release import registry_native as reg


# Increase the build number only when replacing the native set. Div versions
# with the same binding and native profile can share these exact files.
TAG = f"skia-{reg.crates.SKIA}-1"
BASE = f"https://github.com/build-with-div/div/releases/download/{TAG}"


def address(name: str, target: str) -> str:
    prefix = f"skia-binaries-{reg.REVISION[:20]}-{target}-"
    if target not in reg.TARGETS or not re.fullmatch(re.escape(prefix) + r"[a-z0-9_-]+\.tar\.gz", name):
        raise ValueError(f"invalid registry archive for {target}")
    return f"{BASE}/{name}"


def description(file: Path) -> dict:
    return {"name": file.name, "bytes": file.stat().st_size,
            "sha256": reg.skia_prebuilt.sha256_file(file)}


def assemble(artifacts: Path, reports: Path, out: Path, *, commit: str | None = None) -> None:
    version = reg.version()
    archives = reg.native.read_run(artifacts)
    lock = reg.lock_data(archives, BASE, set(reg.TARGETS))
    if len({meta["div"] for _, meta in archives}) != 1:
        raise ValueError("mixed native producer revisions")
    source = archives[0][1]["div"]
    if not re.fullmatch("[a-f0-9]{40}", source) or (commit is not None and commit != source):
        raise ValueError("wrong native producer commit")
    results = []
    for archive, meta in archives:
        target = meta["target"]
        file, = reports.rglob(target + ".json")
        checks = json.loads(file.read_bytes())
        skia = dict(description(archive), url=address(archive.name, target))
        if ((checks["target"], checks["commit"], checks["sha256"]) != (target, meta["div"], skia["sha256"])
                or checks["installs"] < 2 or checks["downloads"] < 1
                or set(checks["frames"]) != set(reg.native.TEMPLATES)
                or not all(re.fullmatch(r"[0-9a-f]{64}", f["sha256"]) for f in checks["frames"].values())):
            raise ValueError(f"missing matching installation checks for {target}")
        if checks.get("cli") != version:
            raise ValueError(f"missing Cargo installation of div-cli {version} on {target}")
        for frame in checks["frames"].values():
            compiled = frame.get("compiled_features")
            if not isinstance(compiled, list) or ("vulkan" in compiled) != reg.archive_vulkan(meta):
                raise ValueError(f"missing matching compiler features for {target}")
        results.append(dict(target=target, skia=skia))
    out.mkdir(parents=True, exist_ok=False)
    (out / "skia-archives.lock").write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8", newline="\n")
    results.sort(key=lambda row: row["target"])
    (out / "downloads.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8", newline="\n")

    # Only this directory is attached to the GitHub release. Keep the lock,
    # website manifest and approval receipt private to the review artifact.
    assets = out / "assets"
    assets.mkdir()
    lines = []
    for archive, meta in sorted(archives, key=lambda pair: pair[1]["target"]):
        shutil.copyfile(archive, assets / archive.name)
        line = f"{reg.skia_prebuilt.sha256_file(archive)}  {archive.name}\n"
        (assets / (archive.name + ".sha256")).write_text(line, encoding="ascii", newline="\n")
        lines.append(line)
    (assets / "SHA256SUMS").write_text("".join(lines), encoding="ascii", newline="\n")
    (out / "source.json").write_text(json.dumps({"commit": source, "tag": TAG}) + "\n",
                                     encoding="ascii", newline="\n")
    with (out / "receipt.sha256").open("w", encoding="ascii", newline="\n") as receipt:
        for path in sorted([*out.glob("*.json"), out / "skia-archives.lock", *assets.iterdir()]):
            print(f"{reg.skia_prebuilt.sha256_file(path)}  {path.relative_to(out).as_posix()}", file=receipt)
    print("Tag", TAG, "producer", source)
    print("Receipt SHA-256", reg.skia_prebuilt.sha256_file(out / "receipt.sha256"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", required=True, type=Path)
    parser.add_argument("--reports", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--commit", help="Require a specific native producer commit")
    args = parser.parse_args()
    assemble(args.artifacts, args.reports, args.out, commit=args.commit)
