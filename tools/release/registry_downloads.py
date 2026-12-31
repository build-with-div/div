"""Generate the optional Skia lock and site manifest from five verified Cargo installs.

Review both files together before putting them in the CLI crate and website.
This command does not modify the checkout or publish anything.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import sys

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.release import registry_native as reg


def description(file: Path) -> dict:
    return {"name": file.name, "bytes": file.stat().st_size,
            "sha256": reg.skia_prebuilt.sha256_file(file)}


def assemble(artifacts: Path, reports: Path, out: Path) -> None:
    version = reg.version()
    archives = reg.native.read_run(artifacts)
    lock = reg.lock_data(archives, f"https://div.build/downloads/{version}", set(reg.TARGETS))
    if len({meta["div"] for _, meta in archives}) != 1:
        raise ValueError("mixed native producer revisions")
    results = []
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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", required=True, type=Path)
    parser.add_argument("--reports", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    assemble(args.artifacts, args.reports, args.out)
