#!/usr/bin/env python3
"""Capture pinned Chromium 147's boxes of every native control at real zoom.

A native control's default size (a select, a date or file input, a checkbox)
must be the same number of CSS pixels at every display scale, up to the
rounding Chromium does in device pixels. This records each control's
`getBoundingClientRect` at the scales of `capture_device_pixel_boxes_oracle.py`
and with its launch flags, its deterministic Ahem Fontconfig profile and its
two-equal-captures rule; only the pages differ. `divui`'s
`native_control_scales.rs` compares Div with this fixture.

Run it as that script is run, in a network namespace whose only interface is
loopback:

    unshare --user --map-root-user --net sh -c 'ip link set lo up && exec \\
        python3 tools/qualification/capture_native_control_boxes_oracle.py --chrome ...'

On a Mac it runs as it is and writes `chromium-macos.json`.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/qualification"))
import mac_chrome  # noqa: E402

BOXES = ROOT / "tools/qualification/capture_device_pixel_boxes_oracle.py"
FIXTURE = ROOT / "tests/fidelity/fixtures/native-control-boxes-v1" / f"chromium-{mac_chrome.PLATFORM}.json"

# name: (tag, attributes, text content or option labels)
CONTROLS = [
    *[(f"input_{kind}", "input", {"type": kind}, None) for kind in (
        "text", "search", "password", "email", "url", "tel", "number", "date", "time",
        "datetime-local", "month", "week", "color", "range", "checkbox", "radio", "file",
        "button", "submit", "reset")],
    ("input_button_value", "input", {"type": "button", "value": "Go"}, None),
    ("button", "button", {}, "Go"),
    ("select", "select", {}, ["One", "Two"]),
    ("select_multiple", "select", {"multiple": ""}, ["One", "Two"]),
    ("select_size_3", "select", {"size": "3"}, ["One", "Two"]),
    ("textarea", "textarea", {}, None),
    ("progress", "progress", {}, None),
    ("meter", "meter", {}, None),
]

# The controls, one at a time, in flow in an absolutely placed box, with only
# their font set; then checkboxes and radios stretched by a flex container as
# in WPT `stretch-flex-item-checkbox-input`.
PAGE = (
    '<div id="host" style="position:absolute;left:20px;top:20px"></div>',
    """
      const host = el("host");
      const controls = CONTROLS_JSON;
      for (const [name, tag, attributes, content] of controls) {
        const control = document.createElement(tag);
        for (const [key, value] of Object.entries(attributes)) control.setAttribute(key, value);
        control.style.font = "16px Ahem";
        if (Array.isArray(content)) {
          for (const label of content) {
            const option = document.createElement("option"); option.textContent = label;
            control.append(option);
          }
        } else if (content !== null) control.textContent = content;
        host.append(control); await settle();
        steps[name] = bounds(control);
        control.remove();
      }
      for (const kind of ["checkbox", "radio"]) {
        for (const column of [false, true]) {
          const flex = document.createElement("div");
          flex.style.cssText = "display:flex;width:50px;height:50px" +
            (column ? ";flex-direction:column" : "");
          const control = document.createElement("input");
          control.type = kind;
          control.style.cssText = (column ? "height" : "width") + ":100%;margin:0";
          flex.append(control); host.append(flex); await settle();
          steps[`stretched_${kind}_${column ? "column" : "row"}`] = bounds(control);
          flex.remove();
        }
      }
    """,
)


def main() -> int:
    spec = importlib.util.spec_from_file_location("capture_device_pixel_boxes_oracle", BOXES)
    boxes = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(boxes)
    script = PAGE[1].replace("CONTROLS_JSON", json.dumps(
        [[name, tag, attributes, content] for name, tag, attributes, content in CONTROLS]))
    boxes.CASES = {"native_controls": (640, 480, PAGE[0], script)}
    boxes.TEXT_CASES = ()
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    boxes.only_loopback()
    scales = {}
    with tempfile.TemporaryDirectory(prefix="div-native-control-boxes-") as directory:
        for scale in boxes.SCALES:
            pair = [boxes.capture(args.chrome, scale, Path(directory), False) for _ in range(2)]
            if pair[0] != pair[1]:
                raise RuntimeError(f"the two captures at {scale} differ")
            scales[f"{scale:g}"] = pair[0]
    document = {
        "chromium": boxes.CHROMIUM_VERSION,
        "platform": mac_chrome.PLATFORM,
        "method": "headless CDP, --force-device-scale-factor above 1, two equal captures",
        "sha256": {"chrome": boxes.sha256(args.chrome), "Ahem.ttf": boxes.sha256(boxes.AHEM),
                   "ahem_noaa.conf": boxes.sha256(boxes.FONTS / "ahem_noaa.conf"),
                   "script": boxes.sha256(Path(__file__)), "boxes_script": boxes.sha256(BOXES)},
        "scales": scales,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
