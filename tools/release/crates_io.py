"""Prepare an immutable crates.io receipt. Only the protected job can use it for publication."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.release import registry_downloads, registry_mirror, registry_native, verify_crates as crates

REPO = "build-with-div/div"
AGENT = f"Div-release-check (https://github.com/{REPO})"
TOKEN = "CARGO_REGISTRY_TOKEN"


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def index_state(name: str, version: str, digest: str) -> str:
    """The first alpha may resume only at an identical, non-yanked registry entry."""
    url = "https://index.crates.io/" + registry_mirror.index_path(name).as_posix()
    request = Request(url, headers={"User-Agent": AGENT, "Cache-Control": "no-cache"})
    try:
        with urlopen(request, timeout=30) as response:
            entries = [json.loads(line) for line in response if line.strip()]
    except HTTPError as error:
        if error.code == 404:
            return "new"
        raise
    for entry in entries:
        if (entry["name"], entry["vers"]) == (name, version):
            if not entry["yanked"] and entry["cksum"] == digest:
                return "identical"
            raise ValueError(f"conflicting version or yanked archive for {name}")
    raise ValueError(f"review existing ownership of {name} before a first release")


def archive_dir(target: Path, name: str, version: str) -> Path:
    # Cargo leaves dry-run archives in tmp-crate on recent toolchains.
    package = target / "package"
    choices = [folder for folder in (package / "tmp-crate", package)
               if (folder / f"{name}-{version}.crate").is_file()]
    if len(choices) != 1:
        raise ValueError(f"expected one dry-run archive for {name}")
    return choices[0]


def cargo(source: Path, target: Path, *args: str, token: str | None = None) -> None:
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), GIT_CEILING_DIRECTORIES=str(source.parent))
    env.pop(TOKEN, None)
    if token:
        env[TOKEN] = token
    subprocess.run(["cargo", *args], cwd=source, env=env, check=True)


def prepare(work: Path, review: Path) -> None:
    """Run the entire Cargo verification with no registry credentials."""
    if os.environ.get(TOKEN):
        raise ValueError("the rehearsal must run without the upload token")
    source, target = work / "source", work / "dry"
    work.mkdir(parents=True, exist_ok=False)
    review.mkdir(parents=True, exist_ok=False)
    crates.stage(source)
    version = registry_native.version()
    head = (source / ".div-registry-stage").read_text().strip()
    subprocess.run(["cargo", "metadata", "--all-features", "--format-version", "1"],
                   cwd=source, check=True, stdout=subprocess.DEVNULL)
    crates.check_dependencies(source)
    cargo(source, target, "publish", "--registry", "crates-io", "--workspace", "--locked", "--dry-run")
    folder = archive_dir(target, crates.ORDER[0], version)
    problems = crates.audit(folder, source)
    if problems:
        raise ValueError("\n".join(problems))
    shutil.copyfile(source / "Cargo.lock", review / "Cargo.lock")
    receipt = {"commit": head, "version": version, "lock": sha(review / "Cargo.lock"), "packages": {}}
    for name in crates.ORDER:
        path = folder / f"{name}-{version}.crate"
        shutil.copyfile(path, review / path.name)
        receipt["packages"][name] = sha(path)
    file = review / "receipt.json"
    file.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n")
    lines = [f"### Div {version} · crates.io dry run", "", f"Commit `{head}`", "",
             f"Receipt SHA-256 `{sha(file)}`", "", "No packages uploaded by this job.", "",
             "| Order | Package | Index | Bytes |", "| ---: | --- | --- | ---: |"]
    for pos, (name, digest) in enumerate(receipt["packages"].items(), 1):
        state = index_state(name, version, digest)
        size = (review / f"{name}-{version}.crate").stat().st_size
        lines.append(f"| {pos} | {name} | {state} | {size} |")
        time.sleep(1)
    summary = "\n".join(lines) + "\n"
    print(summary)
    (review / "summary.md").write_text(summary, encoding="utf-8")
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as output:
            output.write(summary)
    if "GITHUB_OUTPUT" in os.environ:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            print(f"receipt={sha(file)}", file=output)


def approved(review: Path) -> dict:
    env = os.environ
    file = review / "receipt.json"
    receipt = json.loads(file.read_bytes())
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=crates.ROOT, text=True).strip()
    if not (env.get("GITHUB_ACTIONS") == "true" and env.get("GITHUB_REPOSITORY") == REPO
            and env.get("GITHUB_EVENT_NAME") == "workflow_dispatch" and env.get("GITHUB_REF") == "refs/heads/main"
            and env.get("GITHUB_SHA") == receipt["commit"] == head
            and env.get("APPROVED_RECEIPT") == sha(file)
            and receipt["version"] == registry_native.version() == "0.1.0-alpha.1"
            and tuple(receipt["packages"]) == crates.ORDER and sha(review / "Cargo.lock") == receipt["lock"]):
        raise ValueError("requires the approved first-alpha receipt and a manual run at that commit on main")
    return receipt


def check_downloads() -> None:
    """Check the embedded lock against the site and the public bytes before any registry write."""
    lock = json.loads((crates.ROOT / "crates/div-cli/skia-archives.lock").read_bytes())
    rows = json.loads((crates.ROOT / "site/src/data/downloads.json").read_bytes())
    targets = sorted(registry_native.TARGETS)
    if (lock.get("rust_skia") != registry_native.REVISION or lock.get("skia_bindings") != crates.SKIA
            or sorted(a["target"] for a in lock["archives"]) != targets
            or sorted(r["target"] for r in rows) != targets):
        raise ValueError("the checked-in Skia lock and site must match the approved five-host set")
    for item in lock["archives"]:
        skia, = [row["skia"] for row in rows if row["target"] == item["target"]]
        url = registry_downloads.address(skia["name"], item["target"])
        if (skia["url"] != url or item["url"] != url
                or (item["bytes"], item["sha256"]) != (skia["bytes"], skia["sha256"])):
            raise ValueError("embedded and public Skia records differ")
        with urlopen(Request(url, headers={"User-Agent": AGENT}), timeout=90) as response:
            data = response.read(skia["bytes"] + 1)
        if len(data) != skia["bytes"] or hashlib.sha256(data).hexdigest() != skia["sha256"]:
            raise ValueError("public Skia archive differs from the approved bytes")


def publish(work: Path, review: Path) -> None:
    # A separate fresh runner executes no dependency build scripts with the secret.
    token = os.environ.pop(TOKEN, "")
    if not token:
        raise ValueError("missing crates-io environment credential")
    receipt = approved(review)
    version = receipt["version"]
    check_downloads()
    source = work / "source"
    crates.stage(source)
    shutil.copyfile(review / "Cargo.lock", source / "Cargo.lock")
    for name, digest in receipt["packages"].items():
        index_state(name, version, digest)
        time.sleep(1)
    # A new account can publish five crates in a burst. Pace subsequent
    # new names and allow for the previous burst when resuming a run.
    existing = 0
    for name, digest in receipt["packages"].items():
        if index_state(name, version, digest) == "identical":
            existing += 1
            print(f"{name} already published with the approved checksum", flush=True)
            continue
        target = work / name
        args = ("publish", "--registry", "crates-io", "--locked", "--no-verify", "--package", name)
        cargo(source, target, *args, "--dry-run")
        path = archive_dir(target, name, version) / f"{name}-{version}.crate"
        if sha(path) != digest:
            raise ValueError(f"single-package dry run changed the approved bytes of {name}")
        if existing >= 5:
            time.sleep(610)
        # The full build ran in the credential-free job. Do not retry
        # an ambiguous upload. A new run can check the public index.
        cargo(source, target, *args, token=token)
        for _ in range(30):
            if index_state(name, version, digest) == "identical":
                break
            time.sleep(10)
        else:
            raise ValueError(f"{name} is not visible with the approved digest")
        existing += 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["prepare", "publish"])
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--review", required=True, type=Path)
    options = parser.parse_args()
    (prepare if options.action == "prepare" else publish)(options.work.resolve(), options.review.resolve())
