#!/usr/bin/env python3
"""Compare two component renderers against the same 1,080 Chrome pictures.

Run capture_popup_text_oracle.py --components first. Use --popups to
point at its components directory. State pictures are captured once for
both binaries. --states can reuse a state_pictures.py results directory.
"""

import argparse
import concurrent.futures
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/fidelity/components/harness"))
import reference_harness as harness  # noqa: E402
import state_pictures as states  # noqa: E402


def name(row):
    if "picture" not in row:
        return row["fixture"] + ".png"
    picture = row["picture"] or f"rest/{row['page']}/{row['fixture']}"
    return f"{picture}-{row['theme']}.png"


def render_states(renderer, profile, directory):
    subprocess.run(
        [str(renderer), "states", str(states.STATES), str(directory),
         "--viewport", f"{profile.logical_width}x{profile.logical_height}",
         "--scale", f"{profile.device_scale:g}"],
        env=harness.pixel_runner.openui_environment(use_real_font=True),
        check=True, timeout=3600, stdout=subprocess.DEVNULL)


def popup_details(item, reference, before, after, sample):
    """Localize differences without changing the whole-picture comparison."""
    if sample["rgba_sha256"] != item["before"]["chromium_rgba_sha256"]:
        raise ValueError(f"{reference}: line measurements belong to another picture")
    boxes = [line["device_rect"] for line in sample["lines"] if line["ink"]]
    expected = states.pixels(reference.read_bytes())
    old = states.pixels(before.read_bytes())
    new = states.pixels(after.read_bytes())
    for side, image in [("before", old), ("after", new)]:
        diff = states.difference_mask(expected, image)
        item[side]["outside_text_pixels"] = states.outside_text(diff, boxes, 1)
    item["changed_outside_text_pixels"] = states.outside_text(
        states.difference_mask(old, new), boxes, 1)
    item["lines"] = []
    for line in sample["lines"]:
        if not line["ink"]:
            continue
        box = line["device_rect"]
        item["lines"].append({
            "text": line["text"], "smoothing": line["smoothing"],
            "before": states.difference_mask(expected.crop(box), old.crop(box)).histogram()[255],
            "after": states.difference_mask(expected.crop(box), new.crop(box)).histogram()[255],
        })


def compare_profile(args, profile, pages, evidence, samples):
    key = profile.name
    root = args.results_dir / key
    if args.states is None:
        config = argparse.Namespace(renderer=args.before, states=states.STATES, picture=[],
                                    results_dir=args.results_dir, chrome=args.chrome)
        states.run_profile(profile, states.load_states(), config, pages)
    else:
        render_states(args.before, profile, root / "div")
    render_states(args.after, profile, root / "after")
    results = []
    for row in evidence:
        if row["profile"] != key:
            continue
        file = name(row)
        if "picture" in row:
            reference = (args.states or args.results_dir) / key / "chromium" / file
            group = "states"
        else:
            reference = args.popups / key / file
            group = "open" if "-open-" in file else "closed"
        item = dict(profile=key, group=group, file=file, component=row["component"])
        for side, renderer, folder in [("before", args.before, "div"), ("after", args.after, "after")]:
            target = root / folder / file
            if group != "states":
                target.parent.mkdir(parents=True, exist_ok=True)
                error = harness.render_openui(renderer, row["fixture"], profile, target)
                if error:
                    raise RuntimeError(f"{target}: {error}")
            comparison = harness.compare_images(reference, target)
            if comparison["status"] == "error":
                raise RuntimeError(f"{target}: {comparison}")
            item[side] = comparison
        item["same_reference"] = item["before"]["chromium_rgba_sha256"] == row["chromium_rgba_sha256"]
        item["delta"] = item["after"]["mismatched_pixels"] - item["before"]["mismatched_pixels"]
        if group != "states" and samples:
            popup_details(item, reference, root / "div" / file, root / "after" / file,
                          samples[key, row["fixture"]])
        results.append(item)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, required=True)
    parser.add_argument("--chrome", type=Path, default=harness.DEFAULT_CHROME)
    parser.add_argument("--popups", type=Path, default=ROOT / "out/popup-text/components")
    parser.add_argument("--states", type=Path)
    parser.add_argument("--results-dir", type=Path, default=ROOT / "out/popup-comparison")
    args = parser.parse_args()
    version = harness.chromium_version(args.chrome)
    if version != harness.EXPECTED_CHROMIUM:
        raise SystemExit(f"unexpected Chrome {version}")
    evidence = []
    for filename in ("popups-v1.json", "states-v1.json"):
        path = states.STATES.parent / "evidence" / filename
        evidence.extend(json.loads(path.read_text(encoding="utf-8"))["results"])
    measurements = args.popups.parent / "components.json"
    samples = {}
    if measurements.exists():
        samples = {(row["profile"], row["fixture"]): row
                   for row in json.loads(measurements.read_text(encoding="utf-8"))}
    with tempfile.TemporaryDirectory() as scratch:
        pages = harness.stage_popup_pages(Path(scratch))
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            rows = [row for part in pool.map(
                lambda p: compare_profile(args, p, pages, evidence, samples), harness.census_profiles())
                for row in part]
    summary = {}
    for group, expected in [("closed", 80), ("open", 80), ("states", 920)]:
        subset = [row for row in rows if row["group"] == group]
        if len({(r["profile"], r["file"]) for r in subset}) != expected:
            raise RuntimeError(f"incomplete {group} comparison")
        summary[group] = counts = {
            "total": len(subset),
            "reference_changes": sum(not row["same_reference"] for row in subset),
            "improved": sum(row["delta"] < 0 for row in subset),
            "worse": sum(row["delta"] > 0 for row in subset),
        }
        for side in ("before", "after"):
            counts[side] = sum(row[side]["status"] == "exact" for row in subset)
        print(group, counts)
    harness.write_json(args.results_dir / "results.json", {
        "chromium": version, "chromium_sha256": harness.sha256_file(args.chrome),
        "before_sha256": harness.sha256_file(args.before), "after_sha256": harness.sha256_file(args.after),
        "summary": summary, "results": rows,
    })
    return int(any(row["delta"] > 0 or not row["same_reference"] for row in rows))


if __name__ == "__main__":
    raise SystemExit(main())
