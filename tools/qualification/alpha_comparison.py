"""Collect paired diagnostic reports. Only use disposable, detached worktrees.

The generated WPT registry is too large to compile in one hosted runner.
Partition its module registrations, never a test body or renderer library.
The ordinary qualification runner keeps its own exit code and receipts.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.site import support_matrix

# The same seven module groups used by the December registry comparison.
GROUPS = (
    "css2_floats css_backgrounds css_box css_display css_position html_dialog",
    "css_flexbox", "css_break css_multicol", "css_overflow css_sizing",
    "css_grid", "css_grid", "css_grid",
)
WPT = Path("tests/fidelity/pixel-compare/src/wpt")
CAPTURE = Path("tools/accountability/run_all_pixel_comparisons.py")
# Only the macOS process cleanup change has been checked against the
# baseline harness. Reject any other change until it is reviewed.
MAC_CLEANUP_SHA256 = "509958b7c8d7126de1dadd133c3cd2ffc4e13f9d9ece9a411668e94a684cc0c9"
BASE = "ca2dacb8c20ee38662157cae9c4477d0cd3c5e03"


def pin_capture_harness(tree: Path, out: Path) -> None:
    """Use one browser driver in both disposable diagnostic checkouts."""
    # The oracle identity includes the entire harness, even process cleanup
    # on another OS. Pin the actual capture code before the build receipt
    # is made. Keep the matrix's identity and pixel checks unchanged.
    path = CAPTURE.as_posix()
    source = subprocess.check_output(["git", "show", f"{BASE}:{path}"], cwd=tree)
    driver = tree / CAPTURE
    current = driver.read_bytes()
    if current != source:
        if hashlib.sha256(current).hexdigest() != MAC_CLEANUP_SHA256:
            raise ValueError("unreviewed Chrome capture harness for the paired Linux comparison")
        driver.write_bytes(source)
    diff = subprocess.check_output(["git", "diff", "--", path], cwd=tree)
    (out / "capture-harness.diff").write_bytes(diff)


def registrations(tree: Path, group: int) -> None:
    def keep(path, pattern, selected):
        original = path.read_text(encoding="utf-8").splitlines(keepends=True)
        selected_lines = [line for line in original
                          if not (match := re.search(pattern, line)) or match[1] in selected]
        path.write_text("".join(selected_lines), encoding="utf-8", newline="\n")

    keep(tree / WPT / "mod.rs", r"\bwpt_(\w+)", GROUPS[group].split())
    if group >= 4:
        parts = {str(2 * (group - 4) + n) for n in (0, 1)}
        keep(tree / WPT / "wpt_css_grid/mod.rs", r"\bpart_(\d+)", parts)


def measure(tree: Path, group: int, out: Path, cache: Path, chrome: Path):
    out.mkdir(parents=True)
    pin_capture_harness(tree, out)
    registrations(tree, group)
    diff = subprocess.check_output(["git", "diff", "--", str(WPT)], cwd=tree)
    (out / "registration.diff").write_bytes(diff)
    build = out / "build"
    config = out / "driver.toml"
    config.write_text(
        '[profile.dev]\nopt-level = 3\ndebug-assertions = false\noverflow-checks = false\n'
        '[profile.dev.package.pixel-compare]\nopt-level = 0\n', encoding="ascii")
    subprocess.run([sys.executable, "tools/qualification/build_renderer.py",
                    "--results-dir", build, "--target-dir", cache / "cargo", "--cargo-config", config,
                    "--allow-dirty-diagnostics"], check=True, cwd=tree)
    binary = build / "pixel_compare"
    registered = set(subprocess.check_output([binary, "list"], cwd=tree, text=True).splitlines())
    from tools.qualification import run_renderer_matrix as matrix

    for suite, cases in [("expanded", set(matrix.load_ids(matrix.EXPANDED_IDS))),
                         ("coverage", matrix.coverage_ids())]:
        ids = sorted(cases & registered)
        if not ids:
            continue
        manifest = out / f"{suite}-ids.json"
        manifest.write_text(json.dumps(ids) + "\n", encoding="utf-8")
        results = tree / "out" / suite
        step = subprocess.run([sys.executable, "tools/qualification/run_renderer_matrix.py",
                               "--suite", suite, "--ids-file", manifest, "--results-dir", results,
                               "--cache-dir", cache / "images", "--pixel-compare", binary,
                               "--build-receipt", build / "receipt.json", "--chrome", chrome,
                               "--allow-dirty-diagnostics", "--jobs", "4"], cwd=tree)
        # The matrix reports a nonzero exit for even one differing pixel.
        # Preserve that result. A failed or incomplete capture is never a count.
        summary = results / f"{suite}-summary.json"
        shutil.copyfile(summary, out / summary.name)
        data, properties = support_matrix.read_run(results)
        (out / f"{suite}-properties.json").write_text(
            json.dumps({k: sorted(v) for k, v in properties.items()}, sort_keys=True) + "\n",
            encoding="utf-8")
        (out / f"{suite}-exit.txt").write_text(f"{step.returncode}\n", encoding="ascii")
        result = data["results"]
        if (result["errors"] or result["total"] != 4 * len(ids)
                or step.returncode != int(bool(result["different"] or data.get("residual_ledger", {}).get("error")))):
            raise ValueError(f"invalid capture for {suite}: {result}")
        for profile in data["profiles"]:
            for case in profile["tests"]:
                if case["status"] == "different":
                    folder = Path(profile["profile"]) / case["id"]
                    for name in ("openui.png", "chromium.png"):
                        dest = out / "differences" / folder / name
                        dest.parent.mkdir(parents=True, exist_ok=True)
                        shutil.copyfile(results / folder / name, dest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--group", type=int, choices=range(len(GROUPS)), required=True)
    parser.add_argument("--candidate", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.candidate):
        raise ValueError("full candidate commit required")
    root = ROOT / "out" / "comparison"
    root.mkdir(parents=True, exist_ok=False)
    for key, commit in (("candidate", args.candidate), ("baseline", BASE)):
        tree = root / key
        subprocess.run(["git", "worktree", "add", "--quiet", "--detach", tree, commit], check=True, cwd=ROOT)
        subprocess.run([sys.executable, "tools/fidelity_data.py", "fetch"], check=True, cwd=tree)
        measure(tree, args.group, ROOT / "out" / "reports" / key, root / "cache",
                ROOT / "out/chrome-linux64/chrome")


if __name__ == "__main__":
    main()
