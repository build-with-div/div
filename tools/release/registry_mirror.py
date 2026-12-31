"""Create an isolated Cargo home for the unpublished alpha.

Keep Cargo's own normalized tarballs and index records. Mirror only the
locked third-party crates from Cargo's sparse cache. Never write the
developer's Cargo configuration, cache, credentials or production index.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import shutil
import tomllib

from tools.release import verify_crates as crates


def index_path(name: str) -> Path:
    if len(name) < 3:
        return Path(str(len(name)), name)
    if len(name) == 3:
        return Path("3", name[0], name)
    return Path(name[:2], name[2:4], name)


def record(data: bytes, version: str, checksum: str) -> bytes:
    # Cargo keeps NUL-delimited JSON records in the sparse index cache.
    # Fail closed on an unknown format or a checksum other than the lock's.
    for raw in data.split(b"\0"):
        if raw.startswith(b"{"):
            entry = json.loads(raw)
            if entry["vers"] == version and entry["cksum"] == checksum:
                return raw + b"\n"
    raise ValueError(f"missing sparse index record for {version} with checksum {checksum}")


def prepare(source: Path, packages: Path, home: Path) -> None:
    registry = home / "local"
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry"
    sparse = "index.crates.io-1949cf8c6b5b557f"
    home.mkdir(parents=True, exist_ok=False)
    built = packages / "tmp-registry"
    if not (built / "index").is_dir():
        raise ValueError("Cargo did not prepare the workspace package index")
    for name in crates.ORDER:
        index = index_path(name)
        dest = registry / "index" / index
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(built / "index" / index, dest)
        entry = json.loads(dest.read_bytes())
        filename = f"{name}-{entry['vers']}.crate"
        if hashlib.sha256((packages / filename).read_bytes()).hexdigest() != entry["cksum"]:
            raise ValueError(f"{filename} differs from the workspace index")
        shutil.copyfile(packages / filename, registry / filename)

    for dep in tomllib.loads((source / "Cargo.lock").read_text(encoding="utf-8"))["package"]:
        if "source" not in dep:
            continue
        if dep["source"] != crates.INDEX:
            raise ValueError(f"unpublished dependency {dep['name']}")
        name, version, checksum = dep["name"], dep["version"], dep["checksum"]
        index = index_path(name.lower())
        raw = (cache / "index" / sparse / ".cache" / index).read_bytes()
        dest = registry / "index" / index
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("ab") as output:
            output.write(record(raw, version, checksum))
        filename = f"{name}-{version}.crate"
        archive = cache / "cache" / sparse / filename
        if hashlib.sha256(archive.read_bytes()).hexdigest() != checksum:
            raise ValueError(f"{filename} differs from Cargo.lock")
        shutil.copyfile(archive, registry / filename)
    (home / "config.toml").write_text(
        '[source.crates-io]\nreplace-with = "rehearsal"\n[source.rehearsal]\n'
        f'local-registry = {json.dumps(str(registry))}\n[net]\noffline = true\n',
        encoding="utf-8")
