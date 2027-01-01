"""Audit the seven paired diagnostic artifacts and produce CSS counts.

Example from the root with Pillow installed:
  python tools/site/paired_support.py --artifacts out/measurements \
    --candidate <full-sha> --date YYYY-MM-DD --output out/checked
No output from this command replaces a qualification receipt.
"""
from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.qualification import alpha_comparison as driver, run_renderer_matrix as matrix
from tools.site import support_matrix


def load(path):
    return json.loads(path.read_bytes())


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def read_side(artifacts, side, revision):
    contract = load(matrix.CONTRACT)
    profiles = matrix.contract_profiles(contract, "expanded")
    ids = {"expanded": set(matrix.load_ids(matrix.EXPANDED_IDS)), "coverage": matrix.coverage_ids()}
    seen = {}
    runs = []
    for group in range(len(driver.GROUPS)):
        folder = artifacts / f"comparison-{group}" / side
        receipt = folder / "build/receipt.json"
        build = load(receipt)
        require(build["source"]["commit"] == revision and build["renderer_library_provenance_verified"]
                and build["observed_exit_code"] == 0 and build["source_unchanged"], receipt)
        reports = sorted(folder.glob("*-summary.json"))
        require(reports, folder)
        for path in reports:
            report = load(path)
            suite = report["suite"]
            proof, chrome = report["evidence"], report["chromium"]
            require(report["commit"] == revision and report["source"] == build["source"]
                    and report["openui"]["library_build_receipt_sha256"] == matrix.sha256(receipt)
                    and report["openui"]["binary_sha256"] == build["binary_sha256"]
                    and report["contract_sha256"] == matrix.sha256(matrix.CONTRACT)
                    and chrome["build_identity"] == contract["chromium"]["raster_oracle_build_identity"]
                    and chrome["binary_sha256"] == "0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848"
                    and proof["source_unchanged"] and proof["binary_unchanged"]
                    and proof["qualification_policy_match"] and proof["qualification_backend_match"]
                    and proof["tolerance_pixels"] == 0 and report["results"]["errors"] == 0, path)
            if error := report.get("residual_ledger", {}).get("error"):
                print(f"{path}: {error}", file=sys.stderr)
            names = load(folder / f"{suite}-properties.json")
            require(set(names) == set(load(folder / f"{suite}-ids.json")), path)
            for profile, expected in zip(report["profiles"], profiles, strict=True):
                tests = profile["tests"]
                require(profile["profile"] == expected.name and profile["device_scale"] == expected.scale
                        and chrome["device_scale_methods"][expected.name] == matrix.pixel_runner.device_scale_method(expected.scale)
                        and profile["result_sha256"] == matrix.canonical_sha256(tests)
                        and [t["id"] for t in tests] == sorted(names), path)
                for test in tests:
                    key = (suite, expected.name, test["id"])
                    check_case(seen, key, test)
                    seen[key] = test
            runs.append((report, names))
    expected_keys = {(suite, p.name, name) for suite, cases in ids.items() for p in profiles for name in cases}
    require(seen.keys() == expected_keys, f"{side} frame selection differs from the manifests")
    return runs, seen


def check_case(seen, key, test):
    count = test["mismatched_pixels"]
    require(key not in seen and type(count) is int and count >= 0
            and test["status"] == ("different" if count else "exact")
            and (test["openui_rgba_sha256"] == test["chromium_rgba_sha256"]) == (count == 0),
            f"duplicate or inconsistent frame {key}")


def compare(before, after):
    require(before.keys() == after.keys(), "unpaired frames")
    changes = []
    changed_pixels = 0
    for key in sorted(before):
        a, b = before[key], after[key]
        for field in ("chromium_oracle_identity_sha256", "chromium_rgba_sha256", "raster_configuration"):
            require(a[field] == b[field], f"changed {field} for {key}")
        if a["openui_rgba_sha256"] != b["openui_rgba_sha256"]:
            changed_pixels += 1
            changes.append([*key, a["mismatched_pixels"], b["mismatched_pixels"]])
    return {"frames": len(before), "frames_with_changed_pixels": changed_pixels,
            "exact_lost": sum(old == 0 for *_, old, new in changes),
            "exact_gained": sum(new == 0 for *_, old, new in changes),
            "further_from_chrome": sum(old < new for *_, old, new in changes),
            "changes": changes}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument("--date", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    known = [p["property"] for p in load(support_matrix.PROPERTIES)["properties"]]
    base, previous = read_side(args.artifacts, "baseline", driver.BASE)
    current, measured = read_side(args.artifacts, "candidate", args.candidate)
    delta = compare(previous, measured)
    delta["candidate"] = args.candidate
    delta["baseline"] = driver.BASE
    delta["qualified"] = False
    delta["ownership_errors"] = [r["residual_ledger"]["error"] for r, _ in current
                                 if r.get("residual_ledger", {}).get("error")]
    summary = support_matrix.summarize(current, known, args.date)
    support_matrix.summarize(base, known, args.date)  # Check the reported baseline totals too.
    args.output.mkdir(parents=True, exist_ok=True)
    for name, data in (("support", summary), ("comparison", delta)):
        (args.output / f"{name}.json").write_text(json.dumps(data, indent=1) + "\n",
                                                  encoding="utf-8", newline="\n")
    (args.output / "areas.md").write_text(support_matrix.table(summary), encoding="utf-8", newline="\n")
    print({k: v for k, v in delta.items() if k not in {"changes", "ownership_errors"}})
    print("Reports with ownership errors:", len(delta["ownership_errors"]))
    for label, frames in (("baseline", previous), ("candidate", measured)):
        print(label, Counter((k[0], k[2].split("/")[1] if k[0] == "coverage" else "", v["status"])
                             for k, v in frames.items()))
    if delta["further_from_chrome"]:
        raise SystemExit("Review the regressions in comparison.json before updating the site.")


if __name__ == "__main__":
    main()
