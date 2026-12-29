"""Prepare the manual run. Only out/results and out/programs become artifacts."""

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

from tools.assistive import runner_only
from tools.assistive.steps import load

HERE = Path(__file__).resolve().parent
OUT = Path("out").resolve()
PROGRAMS = OUT / "programs"
RESULTS = OUT / "results"
WINDOWS = sys.platform == "win32"
CHROME = "147.0.7727.50"
NVDA = "2026.3.3"


def selected(only: str) -> list:
    paths = {path.stem: path for path in sorted((HERE / "steps").glob("*.txt"))}
    names = [name.strip() for name in only.split(",")] if only else sorted(paths, key=lambda n: n.startswith("gallery-"))
    unknown = set(names) - paths.keys()
    if unknown or not names:
        raise ValueError(f"unknown steps {sorted(unknown)}, choose from {list(paths)}")
    return [load(paths[name]) for name in dict.fromkeys(names)]


def check(path: Path, expected: str) -> None:
    with path.open("rb") as stream:
        actual = hashlib.file_digest(stream, "sha256" if len(expected) == 64 else "md5").hexdigest()
    if actual != expected:
        raise ValueError(f"{path.name} checksum {actual}, expected {expected}")
    print(f"{path.name} checked {actual}", flush=True)


def download(url: str, expected: str) -> Path:
    path = OUT / url.split("/")[-1]
    subprocess.run(["curl", "--fail", "--location", "--silent", "--show-error", "--retry", "3",
                    "--proto", "=https", "--output", path, url], check=True, timeout=300)
    check(path, expected)
    return path


def chrome() -> None:
    folder = "win64" if WINDOWS else "linux64"
    url = f"https://storage.googleapis.com/chrome-for-testing-public/{CHROME}/{folder}/chrome-{folder}.zip"
    if WINDOWS:
        archive = download(url, "d014348fe444480c7490de4411fd3110420d659580a868d882bb929eca3522e9")
        with zipfile.ZipFile(archive) as packed:
            packed.extractall(OUT)
        check(OUT / "chrome-win64/chrome.exe", "5a261cd9e0fa71f40fa5df4b9841da4f3311f9175d2e5868c27cb510ccd28505")
    else:
        # Storage supplies MD5 for this zip. Check the executable by SHA-256 too.
        archive = download(url, "2ef4e7046c9a2069fc96fb60fc395c77")
        subprocess.run(["unzip", "-q", archive, "-d", OUT], check=True)
        check(OUT / "chrome-linux64/chrome", "0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848")
    (RESULTS / "chrome.txt").write_text(f"Chrome for Testing {CHROME} {folder}\n", encoding="utf-8")


def nvda() -> None:
    installer = download(f"https://github.com/nvaccess/nvda/releases/download/release-{NVDA}/nvda_{NVDA}.exe",
                         "30825468ff67afa161c7be0ba28560faa5a93a16a99f7e374a0f966612aeeb8e")
    portable = OUT / "nvda"
    subprocess.run([installer, "--create-portable-silent", f"--portable-path={portable}"],
                   check=True, timeout=240, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    end = time.monotonic() + 60
    while not (portable / "nvda.exe").is_file():
        if time.monotonic() > end:
            raise TimeoutError("NVDA did not create the portable executable")
        time.sleep(0.5)
    (RESULTS / "nvda.txt").write_text(f"NVDA portable {NVDA}\n", encoding="utf-8")


def programs() -> list[str]:
    return [name + (".exe" if WINDOWS else "") for name in os.environ["DEMOS"].split()]


def pack() -> None:
    PROGRAMS.mkdir(parents=True)
    release = Path(os.environ["CARGO_TARGET_DIR"]) / "release"
    for name in programs():
        shutil.copy2(release / name, PROGRAMS)
    (PROGRAMS / "commit.txt").write_text(os.environ["GITHUB_SHA"] + "\n", encoding="ascii")


def identify() -> None:
    RESULTS.mkdir(parents=True, exist_ok=True)
    commit = (PROGRAMS / "commit.txt").read_text(encoding="ascii").strip()
    summary = (f"Programs {commit}\nDrivers {os.environ['GITHUB_SHA']}\n"
               f"Image {os.environ.get('ImageOS')} {os.environ.get('ImageVersion')} {platform.platform()}\n")
    print(summary)
    (RESULTS / "build.txt").write_text(summary, encoding="utf-8")
    for name in programs():
        path = PROGRAMS / name
        if not path.is_file():
            raise FileNotFoundError(path)
        if not WINDOWS:
            path.chmod(0o755)


def select() -> None:
    print("Scenarios:", [scenario.name for scenario in selected(os.environ.get("ONLY", ""))])
    if missing := {item.program for item in selected("")} - set(os.environ["DEMOS"].split()):
        raise ValueError(f"missing programs {missing}")


if __name__ == "__main__":
    actions = {"select": select, "pack": pack, "identify": identify, "chrome": chrome, "nvda": nvda}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=actions)
    args = parser.parse_args()
    runner_only.require()
    actions[args.action]()
