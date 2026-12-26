#!/usr/bin/env python3
"""Capture the exceptions pinned Chromium 147 throws from `HTMLDialogElement`'s
`show()`, `showModal()`, `close()` and `requestClose()`.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, bring `lo` up, then run

    python3 tools/qualification/capture_dialog_messages_oracle.py --chrome PATH

It drives Chrome-for-Testing 147.0.7727.50 headless through CDP at 1x, with
no input. Each case runs on a fresh page, calls the methods by script and
records the exception's `name` and `message`, or that none was thrown. The
capture runs twice and the two runs must match. The cases:

- `showModal_disconnected`, `show_disconnected`: a dialog that is not in a
  document;
- `showModal_open_nonmodal`: `showModal()` after `show()`;
- `show_open_modal`: `show()` after `showModal()`;
- `showModal_popover_open`, `show_popover_open`: a dialog that is showing as
  a popover (`popover="auto"`, `showPopover()`);
- `close_not_open`, `requestClose_not_open`: a closed dialog in the document.

The unit test `the_exception_messages_are_chromium_s` in
`crates/div-engine/src/dialog.rs` holds these values.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/dialog-messages-v1/chromium-linux.json"

PAGE = "<!doctype html><meta charset=utf-8><body></body>"
# Each case: the steps before the call, then the call whose outcome is
# recorded. `d` is a new `dialog` element.
CASES = {
    "showModal_disconnected": ("", "d.showModal()"),
    "show_disconnected": ("", "d.show()"),
    "showModal_open_nonmodal": ("document.body.append(d); d.show();", "d.showModal()"),
    "show_open_modal": ("document.body.append(d); d.showModal();", "d.show()"),
    "showModal_popover_open": ("d.popover = 'auto'; document.body.append(d); d.showPopover();", "d.showModal()"),
    "show_popover_open": ("d.popover = 'auto'; document.body.append(d); d.showPopover();", "d.show()"),
    "close_not_open": ("document.body.append(d);", "d.close()"),
    "requestClose_not_open": ("document.body.append(d);", "d.requestClose()"),
}
RUN = """(() => {{ const d = document.createElement('dialog'); {setup}
  try {{ {call}; }} catch (e) {{ return {{name: e.name, message: e.message}}; }}
  return null; }})()"""


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "page.html"
    page.write_text(PAGE, encoding="utf-8")
    result = {}
    with offsets.LinuxChrome(chrome) as browser:
        for case, (setup, call) in CASES.items():
            browser.load(page)
            result[case] = browser.evaluate(RUN.format(setup=setup, call=call))
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-dialog-messages-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, script calls only, no input, no network",
        "page": PAGE,
        "cases": {
            "record": "the exception's name and message, or null when none was thrown; "
                      "the steps before the call, then the call",
            "steps": {case: {"setup": setup, "call": call} for case, (setup, call) in CASES.items()},
            "results": first,
        },
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                           encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
