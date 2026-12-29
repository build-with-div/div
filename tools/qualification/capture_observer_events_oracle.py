#!/usr/bin/env python3
"""Record what pinned Chromium 147 reports for `IntersectionObserver`,
`scrollend`, `querySelector` and `CustomEvent`, for
`crates/divui/tests/observer_events_oracle.rs`.

- `intersections`: trees of boxes, an observer's options and steps that scroll
  or restyle a box; for each step the entries that the callback receives, or
  `null` when it is not called. `intersections_at_1.25` and so on are the same
  on a screen with more pixels.
- `init`: which margins and thresholds the constructor accepts, and what it
  keeps or throws.
- `scroll_ends`: the `scroll` and `scrollend` events of scripted scrolls, with
  the animation frames between them. A smooth scroll's frames depend on the
  machine, so only the order of its events is kept.
- `scroll_inputs`: the order of the events while a wheel turns three times, and
  while a finger drags the content, rests and leaves.
- `selectors`: what `matches`, `closest` and `querySelectorAll` give on a tree.

    python3 tools/qualification/capture_observer_events_oracle.py \\
        --chrome out/chrome-linux64/chrome

Everything is captured twice and must repeat.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

OUTPUT = ROOT / "tests/fidelity/fixtures/observer-events-v1/chromium-linux.json"

# A box is [id, style, children], a `div`, or [id, style, children, tag,
# attributes] for an element of SVG.
SCROLLER = "width:100px;height:100px;overflow:hidden;"
TALL = [["before", "height:150px", []], ["target", "width:50px;height:40px", []],
        ["after", "height:300px", []]]
INTERSECTIONS = {
    "viewport": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px", []],
                 ["after", "height:600px", []]],
        "thresholds": [0, 0.5, 1],
        "steps": [["scroll", "", 0, 49], ["scroll", "", 0, 50], ["scroll", "", 0, 60],
                  ["scroll", "", 0, 70], ["scroll", "", 0, 71], ["scroll", "", 0, 90],
                  ["scroll", "", 0, 200], ["scroll", "", 0, 380], ["scroll", "", 0, 390],
                  ["scroll", "", 0, 391]],
    },
    "threshold_only_half": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px", []],
                 ["after", "height:600px", []]],
        "thresholds": [0.5],
        "steps": [["scroll", "", 0, 60], ["scroll", "", 0, 70], ["scroll", "", 0, 60],
                  ["scroll", "", 0, 0]],
    },
    "threshold_only_one": {
        "tree": [["target", "width:80px;height:40px", []]],
        "thresholds": [1],
        "steps": [["style", "target", "width:80px;height:400px"],
                  ["style", "target", "width:80px;height:300px"]],
    },
    "root_margin_px": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px", []],
                 ["after", "height:600px", []]],
        "root_margin": "10.5px 20px 60px -30px",
        "steps": [["scroll", "", 0, 5]],
    },
    "root_margin_percent": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px", []]],
        "root_margin": "10% 25%",
        "steps": [],
    },
    "scroller": {
        "tree": [["root", SCROLLER + "border:3px solid;padding:7px;margin:11px", TALL]],
        "root": "root", "thresholds": [0, 0.25, 1],
        "steps": [["scroll", "root", 0, 43], ["scroll", "root", 0, 50],
                  ["scroll", "root", 0, 60], ["scroll", "root", 0, 100],
                  ["scroll", "root", 0, 197], ["scroll", "root", 0, 260]],
    },
    "scroller_margin": {
        "tree": [["root", SCROLLER, TALL]],
        "root": "root", "root_margin": "50% 0px",
        "steps": [["scroll", "root", 0, 10]],
    },
    "root_without_clip": {
        "tree": [["root", "width:100px;height:100px;border:5px solid;padding:3px",
                  [["target", "width:50px;height:40px;margin-top:80px", []]]]],
        "root": "root", "steps": [],
    },
    "scroller_between": {
        "tree": [["box", SCROLLER, TALL]],
        "steps": [["scroll", "box", 0, 60], ["scroll", "box", 0, 80]],
    },
    "root_margin_does_not_grow_a_scroller_between": {
        "tree": [["box", SCROLLER, TALL]], "root_margin": "200px", "steps": [],
    },
    "scroll_margin": {
        "tree": [["box", SCROLLER, TALL]], "scroll_margin": "60px", "steps": [],
    },
    "scroll_margin_percent": {
        "tree": [["box", SCROLLER, TALL]], "scroll_margin": "75%", "steps": [],
    },
    "scroll_margin_on_the_root": {
        "tree": [["root", SCROLLER, TALL]], "root": "root", "scroll_margin": "60px",
        "steps": [],
    },
    "scroll_margin_and_root_margin_on_the_root": {
        "tree": [["root", SCROLLER, TALL]], "root": "root", "scroll_margin": "30px",
        "root_margin": "10% 0px 25px 0px", "steps": [],
    },
    "scroll_margin_on_the_window": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px", []],
                 ["after", "height:600px", []]],
        "scroll_margin": "60px", "steps": [["scroll", "", 0, 5]],
    },
    "root_margin_fractions": {
        "tree": [["target", "width:80px;height:40px", []]],
        "root_margin": "10.9px 10.5% -10.9px 33.3%", "steps": [],
    },
    "root_margin_fractions_below_zero": {
        "tree": [["target", "width:80px;height:40px", []]],
        "root_margin": "-33.3% 0.9px 0.4px -0.4px", "steps": [],
    },
    "scroll_margin_on_overflow_clip": {
        "tree": [["box", "width:100px;height:100px;overflow:clip", TALL]],
        "scroll_margin": "60px", "steps": [],
    },
    "one_axis_clip": {
        "tree": [["box", "width:100px;height:100px;overflow-x:clip",
                  [["target", "width:200px;height:200px", []]]]],
        "steps": [],
    },
    "clip_path_between": {
        "tree": [["box", "width:100px;height:100px;clip-path:inset(10px 20px 30px 40px)",
                  [["target", "width:100px;height:100px", []]]]],
        "steps": [],
    },
    "fractional_scroller_between": {
        "tree": [["box", "width:100.3px;height:90.7px;margin:10.3px 0 0 10.3px;overflow:hidden",
                  [["target", "width:200px;height:200px", []]]]],
        "steps": [["scroll", "box", 10.5, 20.3]],
    },
    "fractional_clip_between": {
        "tree": [["box", "width:100.3px;height:90.7px;margin:10.3px 0 0 10.3px;overflow:clip;"
                         "border:1.7px solid",
                  [["target", "width:200px;height:200px", []]]]],
        "steps": [],
    },
    "clip_on_the_target": {
        "tree": [["target", "position:absolute;width:100px;height:100px;"
                            "clip:rect(0px, 50px, 40px, 0px)", []]],
        "thresholds": [0, 0.25, 0.5, 0.75, 1],
        "steps": [["style", "target", "position:absolute;width:100px;height:100px"],
                  ["style", "target", "position:absolute;width:100px;height:100px;"
                                      "clip:rect(10px, 200px, 40px, auto)"],
                  ["style", "target", "width:100px;height:100px;clip:rect(0px, 50px, 40px, 0px)"]],
    },
    "clip_leaves_nothing": {
        "tree": [["target", "position:absolute;width:100px;height:100px;"
                            "clip:rect(0px, 0px, 0px, 0px)", []]],
        "steps": [["style", "target", "position:absolute;width:100px;height:100px;"
                                      "clip:rect(40px, 100px, 20px, 0px)"],
                  ["style", "target", "position:absolute;width:100px;height:100px;"
                                      "clip:rect(-50px, 100px, -20px, 0px)"]],
    },
    "clip_between": {
        "tree": [["box", "position:absolute;left:20px;top:10px;width:100px;height:100px;"
                         "border:5px solid;clip:rect(10px, 60px, 50px, 20px)",
                  [["target", "width:100px;height:100px", []]]]],
        "steps": [["style", "box", "position:absolute;left:20px;top:10px;width:100px;"
                                   "height:100px;border:5px solid;clip:rect(0px, 0px, 0px, 0px)"]],
    },
    # `clip` also cuts what is laid out in the box and sticks out of it, but
    # not what the box does not contain.
    "clip_and_positioned_targets": {
        "tree": [["box", "position:absolute;width:100px;height:100px;"
                         "clip:rect(auto, 150px, auto, auto)",
                  [["target", "position:absolute;left:80px;width:100px;height:50px", []],
                   ["fixed", "position:fixed;left:80px;width:100px;height:50px", []]]]],
        "targets": ["target", "fixed"], "steps": [],
    },
    "clip_on_a_scroller": {
        "tree": [["box", "position:absolute;width:100px;height:100px;overflow:hidden;"
                         "clip:rect(0px, 100px, 60px, 10px)", TALL]],
        "scroll_margin": "10px", "thresholds": [0, 0.25, 0.5, 0.75, 1],
        "steps": [["scroll", "box", 0, 100], ["scroll", "box", 0, 150]],
    },
    "clip_and_clip_path_on_a_scroller": {
        "tree": [["box", "position:absolute;width:100px;height:100px;overflow:hidden;"
                         "clip:rect(0px, 100px, 60px, 10px);clip-path:inset(20px 70px 0 0)", TALL]],
        "thresholds": [0, 0.25, 0.5, 0.75, 1],
        "steps": [["scroll", "box", 0, 100], ["scroll", "box", 0, 150]],
    },
    "clip_and_clip_path_with_a_scroll_margin": {
        "tree": [["box", "position:absolute;width:100px;height:100px;overflow:hidden;"
                         "clip:rect(0px, 100px, 60px, 10px);clip-path:inset(20px 70px 0 0)", TALL]],
        "scroll_margin": "10px", "thresholds": [0, 0.25, 0.5, 0.75, 1],
        "steps": [["scroll", "box", 0, 100], ["scroll", "box", 0, 150]],
    },
    "clip_on_the_root": {
        "tree": [["root", "position:absolute;width:100px;height:100px;overflow:hidden;"
                          "clip:rect(0px, 100px, 20px, 0px)", TALL]],
        "root": "root", "steps": [["scroll", "root", 0, 140]],
    },
    "clip_fractions": {
        "tree": [["target", "position:absolute;left:10.3px;width:100.3px;height:90.7px;"
                            "clip:rect(1.3px, 50.6px, 40.2px, 3.7px)", []]],
        "steps": [],
    },
    "clip_turned": {
        "tree": [["box", "position:absolute;left:48px;top:48px;width:100px;height:100px;"
                         "transform:rotate(30deg);clip:rect(0px, 60px, 60px, 0px)",
                  [["target", "width:100px;height:100px", []]]]],
        "steps": [],
    },
    "clip_zoomed": {
        "tree": [["target", "position:absolute;width:80px;height:80px;zoom:1.5;"
                            "clip:rect(0px, 40px, 20px, 0px)", []]],
        "steps": [],
    },
    "clip_path_circle": {
        "tree": [["box", "width:100px;height:100px;clip-path:circle(30px at 40px 50px)",
                  [["target", "width:100px;height:100px", []]]]],
        "steps": [],
    },
    "clip_path_polygon": {
        "tree": [["box", "width:100px;height:100px;"
                         "clip-path:polygon(10px 0, 90px 20px, 50px 80px)",
                  [["target", "width:60px;height:100px", []]]]],
        "steps": [],
    },
    "clip_path_misses": {
        "tree": [["box", "width:100px;height:100px;clip-path:inset(60px 0 0 0)",
                  [["target", "width:50px;height:50px", []]]]],
        "steps": [["style", "box", "width:100px;height:100px"]],
    },
    "own_overflow_and_clip_path": {
        "tree": [["target", "width:100px;height:100px;overflow:hidden;clip-path:inset(10px)",
                  [["inner", "height:300px", []]]]],
        "steps": [],
    },
    "transformed": {
        "tree": [["box", SCROLLER + "margin:60px;transform:rotate(30deg)",
                  [["target", "width:80px;height:200px", []]]]],
        "steps": [],
    },
    "rotated_root": {
        "tree": [["root", SCROLLER + "margin:60px;transform:rotate(30deg)",
                  [["target", "width:80px;height:200px", []]]]],
        "root": "root", "root_margin": "10px", "steps": [],
    },
    "rotated_between": {
        "tree": [["root", "width:200px;height:200px;overflow:hidden",
                  [["box", SCROLLER + "margin:40px;transform:rotate(30deg)",
                    [["target", "width:80px;height:200px;transform:rotate(20deg)", []]]]]]],
        "root": "root", "steps": [],
    },
    "rotated_target": {
        "tree": [["box", SCROLLER,
                  [["target", "margin:50px;width:80px;height:80px;transform:rotate(45deg)",
                    []]]]],
        "steps": [],
    },
    "wrapped_inline": {
        "tree": [["box", "width:100px;height:45px;overflow:hidden;font-size:0;line-height:0;"
                         "padding-top:10px",
                  [["target", "display:inline;padding:5px 0",
                    [["a", "display:inline-block;width:70px;height:20px", []],
                     ["b", "display:inline-block;width:60px;height:20px", []]]]]]],
        "steps": [],
    },
    "threshold_is_met_exactly": {
        "tree": [["before", "height:272px", []], ["target", "width:80px;height:40px", []],
                 ["after", "height:600px", []]],
        "thresholds": [0.7],
        "steps": [["scroll", "", 0, 1], ["scroll", "", 0, 0]],
    },
    "threshold_with_no_exact_number": {
        "tree": [["before", "height:290px", []], ["target", "width:80px;height:50px", []],
                 ["after", "height:600px", []]],
        "thresholds": [0.2, 0.3, 0.9],
        "steps": [["scroll", "", 0, 5], ["scroll", "", 0, 35], ["scroll", "", 0, 34]],
    },
    "scaled_target": {
        "tree": [["box", SCROLLER,
                  [["target", "width:80px;height:80px;transform-origin:0 0;transform:scale(2)",
                    []]]]],
        "steps": [],
    },
    "absolute_past_a_scroller": {
        "tree": [["outer", "position:relative;width:200px;height:150px;overflow:hidden",
                  [["box", "width:100px;height:100px;overflow:hidden",
                    [["target", "position:absolute;left:120px;top:20px;width:50px;height:50px",
                      []]]]]]],
        "steps": [],
    },
    "absolute_past_its_root": {
        "tree": [["outer", "position:relative;width:200px;height:150px;overflow:hidden",
                  [["root", "width:100px;height:100px;overflow:hidden",
                    [["target", "position:absolute;left:20px;top:20px;width:50px;height:50px",
                      []]]]]]],
        "root": "root", "steps": [],
    },
    "fixed": {
        "tree": [["box", SCROLLER,
                  [["target", "position:fixed;left:300px;top:20px;width:50px;height:50px",
                    []]]], ["after", "height:900px", []]],
        "steps": [["scroll", "", 0, 100]],
    },
    "not_a_descendant": {
        "tree": [["root", SCROLLER, []], ["target", "width:50px;height:50px", []]],
        "root": "root", "steps": [],
    },
    "root_observes_itself": {
        "tree": [["target", SCROLLER, []]], "root": "target", "steps": [],
    },
    "display_none": {
        "tree": [["target", "width:50px;height:50px;display:none", []]],
        "steps": [["style", "target", "width:50px;height:50px"],
                  ["style", "target", "width:50px;height:50px;display:none"]],
    },
    "hidden_and_transparent": {
        "tree": [["target", "width:50px;height:50px;visibility:hidden;opacity:0", []]],
        "steps": [],
    },
    "empty_target": {
        "tree": [["before", "height:300px", []], ["target", "width:50px;height:0", []]],
        "steps": [["style", "before", "height:301px"], ["style", "before", "height:100px"]],
    },
    "empty_target_with_thresholds": {
        "tree": [["target", "width:0;height:0", []]], "thresholds": [0, 0.5, 1], "steps": [],
    },
    "fractions": {
        "tree": [["before", "height:280.3px", []],
                 ["target", "width:33.35px;height:40.7px;margin-left:10.6px", []]],
        "steps": [],
    },
    "touching_edge": {
        "tree": [["before", "height:300px", []], ["target", "width:50px;height:50px", []]],
        "steps": [],
    },
    "viewport_scrollbar": {
        "scrollbars": True,
        "tree": [["target", "height:50px", []], ["after", "height:900px", []]],
        "steps": [],
    },
    "scroller_scrollbar": {
        "scrollbars": True,
        "tree": [["root", "width:100px;height:100px;overflow:scroll",
                  [["target", "width:300px;height:300px", []]]]],
        "root": "root", "steps": [],
    },
    "several_targets": {
        "tree": [["one", "height:50px", []], ["two", "height:300px", []],
                 ["three", "height:50px", []], ["four", "height:900px", []]],
        "targets": ["three", "one", "two"],
        "steps": [["scroll", "", 0, 60], ["scroll", "", 0, 0]],
    },
    "root_scrolled_out_of_the_window": {
        "tree": [["before", "height:500px", []], ["root", SCROLLER, TALL],
                 ["below", "height:900px", []]],
        "root": "root",
        "steps": [["scroll", "root", 0, 60], ["scroll", "", 0, 300]],
    },
    "nested_scrollers": {
        "tree": [["root", "width:150px;height:150px;overflow:hidden",
                  [["box", SCROLLER, TALL], ["filler", "height:300px", []]]]],
        "root": "root", "thresholds": [0, 1],
        "steps": [["scroll", "box", 0, 80], ["scroll", "root", 0, 20],
                  ["scroll", "root", 0, 100]],
    },
    "svg_shape": {
        "tree": [["svg", "display:block;width:200px;height:100px",
                  [["target", "", [], "rect", {"x": 150, "y": 20, "width": 100, "height": 50}]],
                  "svg", {}]],
        "steps": [["style", "svg", "display:block;width:200px;height:100px;overflow:visible"]],
    },
    "svg_shape_in_a_scroller": {
        "tree": [["box", SCROLLER,
                  [["svg", "display:block;width:200px;height:300px",
                    [["target", "", [], "circle", {"cx": 50, "cy": 140, "r": 30}]],
                    "svg", {}]]]],
        "steps": [["scroll", "box", 0, 40]],
    },
    "html_in_svg_in_a_scroller": {
        "tree": [["box", SCROLLER,
                  [["svg", "display:block;width:200px;height:300px",
                    [["object", "", [["target", "width:50px;height:50px", []]],
                      "foreignObject", {"x": 10, "y": 120, "width": 80, "height": 80}]],
                    "svg", {}]]]],
        "steps": [["scroll", "box", 0, 40]],
    },
    # The margins of a zoomed box are zoomed too, and kept in 64ths of a pixel.
    "zoomed_root": {
        "tree": [["root", SCROLLER + "zoom:2", TALL]],
        "root": "root", "root_margin": "10px", "scroll_margin": "7px",
        "steps": [["scroll", "root", 0, 35], ["scroll", "root", 0, 45]],
    },
    "zoomed_root_fractions": {
        "tree": [["root", SCROLLER + "zoom:1.3671875", TALL]],
        "root": "root", "root_margin": "-7px 9px 11px -3px", "scroll_margin": "3px",
        "steps": [["scroll", "root", 0, 90]],
    },
    "zoomed_scroller_between": {
        "tree": [["outer", "zoom:1.5", [["middle", SCROLLER + "zoom:2", TALL]]]],
        "root_margin": "10px", "scroll_margin": "10px",
        "steps": [["scroll", "middle", 0, 45], ["scroll", "middle", 0, 60]],
    },
    "zoomed_target": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px;zoom:1.5", []],
                 ["after", "height:600px", []]],
        "thresholds": [0, 0.5, 1],
        "steps": [["scroll", "", 0, 60], ["scroll", "", 0, 84], ["scroll", "", 0, 120]],
    },
    # The document element is a box as any other, not the viewport.
    "document_element_root": {
        "tree": [["before", "height:350px", []], ["target", "width:80px;height:40px", []],
                 ["after", "height:600px", []]],
        "root": "", "root_margin": "20px",
        "steps": [["scroll", "", 0, 60], ["scroll", "", 0, 500]],
    },
    "sticky_target": {
        "tree": [["root", SCROLLER, [["before", "height:160px", []],
                                     ["target", "position:sticky;top:10px;height:40px", []],
                                     ["after", "height:400px", []]]]],
        "root": "root",
        "steps": [["scroll", "root", 0, 100], ["scroll", "root", 0, 300]],
    },
    "perspective": {
        "tree": [["stage", "perspective:200px;width:200px;height:200px",
                  [["target", "width:100px;height:100px;transform:rotateY(45deg)", []]]]],
        "steps": [],
    },
    "fixed_target_in_a_scroller": {
        "tree": [["root", SCROLLER, [["target", "position:fixed;top:0;left:0;width:20px;height:20px", []],
                                     ["after", "height:300px", []]]]],
        "root": "root", "steps": [["scroll", "root", 0, 10]],
    },
    "removed": {
        "tree": [["target", "width:50px;height:50px", []]],
        "steps": [["remove", "target"]],
    },
}
# The device pixels of a CSS pixel that the intersections are recorded at besides 1.
SCALES = [1.25, 1.5, 2]
MARGINS = ["", "0", "0px", "10px", "-5px 10%", "1px 2px 3px", "1px 2px 3px 4px",
           "1px 2px 3px 4px 5px", "1em", "1.5px", "5PX", "auto", "calc(1px + 2px)", "1px,2px",
           "+3px", ".5px", "1e1px", "5 px", "1vw", "1cm"]
THRESHOLDS = [[], [0], [1, 0.5, 0], [0.5, 0.5], [1.1], [-0.1], [0.25, 2], [0.1, 0.7],
              [1, 1, 0]]

SCROLL_BOX = "width:100px;height:100px;overflow:hidden"
# [behaviour, id of the box or "" for the page, left, top]; several scrolls of
# one step run in one task.
SCROLL_ENDS = {
    "instant": [["instant", "box", 0, 40]],
    "page": [["instant", "", 0, 40]],
    "twice": [["instant", "box", 0, 40], ["instant", "box", 0, 80]],
    "there_and_back": [["instant", "box", 0, 40], ["instant", "box", 0, 0]],
    "nowhere": [["instant", "box", 0, 0]],
    "two_boxes": [["instant", "other", 0, 40], ["instant", "box", 0, 40]],
    "past_the_end": [["instant", "box", 0, 9000]],
    "smooth": [["smooth", "box", 0, 40]],
    "smooth_nowhere": [["smooth", "box", 0, 0]],
    "smooth_then_instant": [["smooth", "box", 0, 200], ["instant", "box", 0, 40]],
    "again_from_scroll": [["instant", "box", 0, 40], ["on_scroll", "box", 0, 80]],
    "again_from_scrollend": [["instant", "box", 0, 40], ["on_scrollend", "box", 0, 80]],
    "content_shrinks": [["instant", "box", 0, 200], ["settle"], ["shrink", "box"]],
    "removed": [["instant", "box", 0, 40], ["remove", "box"]],
    "smooth_twice": [["smooth", "box", 0, 200], ["smooth", "box", 0, 40]],
    "smooth_then_back": [["smooth", "box", 0, 200], ["instant", "box", 0, 0]],
    "again_and_again": [["instant", "box", 0, 40], ["on_scroll", "box", 0, 80],
                        ["on_scroll", "box", 0, 120], ["on_scrollend", "other", 0, 40],
                        ["on_scroll", "box", 0, 160], ["on_scroll", "box", 0, 200]],
    "snaps_again_after_layout": [
        ["style", "box", SCROLL_BOX + ";scroll-snap-type:y mandatory"],
        ["style", "tall", "height:50px;margin-top:300px;padding-bottom:300px;"
                          "scroll-snap-align:start"], ["settle"],
        ["style", "tall", "height:50px;margin-top:350px;padding-bottom:300px;"
                          "scroll-snap-align:start"]],
}

SELECTOR_TREE = """
<main id="main" class="page">
 <ul id="list"><li id="one" class="row"><span id="deep"><b id="bold">x</b></span></li>
 <li id="two" class="row on" data-row="2"><input id="field" disabled></li>
 <li id="three" lang="de">:scope</li></ul>
 <p id="last" title="a, b">y</p>
</main>"""
# [search from, selector]
QUERIES = [
    ["", "li"], ["", ".row.on, p"], ["", "main li:nth-child(2)"], ["list", "main li"],
    ["list", "#list"], ["list", "ul > li"], ["", "[title='a, b']"], ["", ":not(li) > b"],
    ["", "li:has(b)"], ["", "nothing"], ["list", ":is(span, input)"], ["", "li + li"],
    ["", ":disabled"], ["one", "*"], ["", ""], ["", "li,"], ["", "li >"], ["", "..row"],
    ["", "p::before"], ["", "[title=a, b]"],
    ["list", ":scope > li"], ["list", ":scope"], ["list", ":scope li > span, :scope ~ p"],
    ["list", "main > :scope > .on"], ["one", ":not(:scope)"], ["one", ":scope + li"],
    ["", ":scope > li"], ["main", ":is(:scope > ul) > li:has(> span)"],
    ["main", "li:has(:scope)"], ["", "li:nth-child(odd of .row)"], ["", "LI.row"],
    ["", "li[data-row='2' i]"], ["", "li:lang(de)"], ["", ":root li"], ["", "li:unknown"],
    ["", "li::unknown"], ["", ":is(li, ..x)"], ["", "#field:enabled"], ["", ":empty"],
]
MATCHES = [["bold", "main b"], ["bold", "span"], ["two", ".row"], ["two", "ul > .on"],
           ["bold", "b,"], ["last", "p:last-child"],
           ["one", ":scope"], ["one", "ul > :scope"], ["one", ":scope > span"],
           ["one", ":not(:scope)"], ["one", ":has(:scope)"]]
CLOSEST = [["bold", "li"], ["bold", "b"], ["bold", ".page"], ["bold", "p"], ["field", "[data-row]"],
           ["bold", "li, span"], ["bold", "li >"], ["deep", ":scope"], ["deep", ":has(:scope)"],
           ["deep", ":not(:scope)"], ["deep", ":has(> :scope)"]]

PAGE = """<!DOCTYPE html><html><head><style id="bars"></style></head>
<body style="margin:0"><script>
const frame = () => new Promise(done => requestAnimationFrame(done));
const settle = async () => {
  for (let i = 0; i < 4; i++) await frame();
  await new Promise(done => setTimeout(done, 20));
};
const box = id => id ? document.getElementById(id) : document.documentElement;
function build(tree, parent) {
  for (const [id, style, children, tag, attributes] of tree) {
    const element = tag ? document.createElementNS('http://www.w3.org/2000/svg', tag)
                        : document.createElement('div');
    for (const name in attributes) element.setAttribute(name, attributes[name]);
    element.id = id;
    element.style.cssText = style;
    parent.append(element);
    build(children, element);
  }
}
async function start(tree, scrollbars) {
  document.getElementById('bars').textContent =
      scrollbars ? '' : 'html { scrollbar-width: none }';
  for (const element of [...document.body.querySelectorAll('div, main, svg')]) element.remove();
  if (typeof tree === 'string') document.body.insertAdjacentHTML('beforeend', tree);
  else build(tree, document.body);
  document.documentElement.scrollTo(0, 0);
  await settle();
}
const rect = r => r && [r.x, r.y, r.width, r.height];
async function intersections(test) {
  await start(test.tree, test.scrollbars);
  let calls = [];
  const observer = new IntersectionObserver(entries => calls.push(entries.map(entry => ({
    id: entry.target.id, intersecting: entry.isIntersecting, ratio: entry.intersectionRatio,
    target: rect(entry.boundingClientRect), shown: rect(entry.intersectionRect),
    root: rect(entry.rootBounds)}))), {
    root: test.root === undefined ? null : box(test.root), rootMargin: test.root_margin ?? '0px',
    scrollMargin: test.scroll_margin ?? '0px', threshold: test.thresholds ?? 0});
  for (const id of test.targets ?? ['target']) observer.observe(box(id));
  await settle();
  const reports = [calls];
  for (const [kind, id, ...rest] of test.steps) {
    calls = [];
    if (kind === 'scroll') box(id).scrollTo(...rest);
    else if (kind === 'style') box(id).style.cssText = rest[0];
    else box(id).remove();
    await settle();
    reports.push(calls);
  }
  observer.disconnect();
  return reports;
}
const inputLog = [];
async function inputPage() {
  await start([['box', 'width:200px;height:200px;overflow:auto',
                [['tall', 'height:3000px', []]]]], false);
  for (const type of ['scroll', 'scrollend', 'wheel'])
    addEventListener(type, () => { if (inputLog.at(-1) !== type) inputLog.push(type); },
                     {capture: true, passive: true});
}
function init(options) {
  try {
    const observer = new IntersectionObserver(() => {}, options);
    return {root_margin: observer.rootMargin, scroll_margin: observer.scrollMargin,
            thresholds: [...observer.thresholds]};
  } catch (error) {
    return {error: error.name};
  }
}
async function scrollEnds(steps, style) {
  await start([['box', style, [['tall', 'height:900px', []]]],
               ['other', style, [['tall2', 'height:900px', []]]],
               ['page', 'height:2000px', []]], false);
  const log = [];
  let running = true;
  const listeners = {};
  const record = event => {
    const target = event.target === document ? '' : event.target.id;
    log.push([event.type, target, event.bubbles, event.cancelable,
              event.constructor.name, box(target).scrollTop]);
    const next = listeners[event.type]?.shift();
    if (next) box(next[0]).scrollTo(next[1], next[2]);
  };
  for (const type of ['scroll', 'scrollend']) document.addEventListener(type, record, true);
  const count = () => { if (running) { log.push(['frame']); requestAnimationFrame(count); } };
  await frame();
  requestAnimationFrame(count);
  for (const [kind, id, left, top] of steps) {
    if (kind === 'settle') { await settle(); await settle(); log.length = 0; }
    else if (kind === 'remove') box(id).remove();
    else if (kind === 'shrink') box(id).firstChild.style.height = '150px';
    else if (kind === 'style') box(id).style.cssText = left;
    else if (kind.startsWith('on_')) (listeners[kind.slice(3)] ??= []).push([id, left, top]);
    else box(id).scrollTo({left, top, behavior: kind});
  }
  for (let i = 0; i < 12; i++) await settle();
  running = false;
  for (const type of ['scroll', 'scrollend']) document.removeEventListener(type, record, true);
  // Leading and trailing frames say nothing.
  while (log.length && log[0][0] === 'frame') log.shift();
  while (log.length && log.at(-1)[0] === 'frame') log.pop();
  return log;
}
async function selectors(tree, queries, matches, closest) {
  await start(tree, false);
  const attempt = run => { try { return run(); } catch (error) { return {error: error.name}; } };
  const from = id => id ? box(id) : document;
  const own = element => element.id && element.id !== 'bars';
  return {
    queries: queries.map(([id, text]) => attempt(() => {
      const all = [...from(id).querySelectorAll(text)];
      if (from(id).querySelector(text) !== (all[0] ?? null)) throw new Error('first differs');
      // The page's own elements have no counterpart in the test's tree.
      return all.filter(own).map(element => element.id);
    })),
    matches: matches.map(([id, text]) => attempt(() => box(id).matches(text))),
    closest: closest.map(([id, text]) => attempt(() => box(id).closest(text)?.id ?? null)),
  };
}
function customEvent() {
  const data = {color: 7}, seen = [];
  const listen = event => seen.push([event.type, event.detail === data, event.bubbles,
                                     event.cancelable, event.eventPhase]);
  document.addEventListener('picked', listen);
  const event = new CustomEvent('picked', {detail: data, bubbles: true});
  const allowed = document.body.dispatchEvent(event);
  document.removeEventListener('picked', listen);
  return {seen, allowed, without: new CustomEvent('picked').detail};
}
</script></body></html>
"""


def without_smooth_frames(name: str, log: list) -> list:
    """A smooth scroll reports as many offsets as frames fit into it."""
    if not name.startswith("smooth"):
        return log
    kept = []
    for entry in log:
        if entry[0] == "frame":
            continue
        entry = entry[:5]
        if entry[0] == "scroll" and kept and kept[-1] == entry:
            continue
        kept.append(entry)
    return kept


class ZoomedChrome(offsets.LinuxChrome):
    """The same page on a screen of `scale` device pixels for a CSS pixel."""

    def __init__(self, chrome: Path, scale: float):
        super().__init__(chrome)
        self.scale = scale
        launch = self.harness.device_scale_launch
        self.harness.device_scale_launch = (
            lambda width, height, _: launch(width, height, scale))

    def load(self, html: Path) -> None:
        self.client.command("Page.navigate", {"url": html.resolve().as_uri()})
        self.evaluate(
            "new Promise(resolve => { const done = () => requestAnimationFrame(() => "
            "requestAnimationFrame(resolve));"
            "if (document.readyState === 'complete') done();"
            "else addEventListener('load', done, {once: true}); })", await_promise=True)
        metrics = self.evaluate("[innerWidth, innerHeight, devicePixelRatio]")
        if metrics != [400, 300, self.scale]:
            raise RuntimeError(f"unexpected viewport: {metrics}")


def run(browser, name, *arguments):
    text = ", ".join(json.dumps(argument) for argument in arguments)
    return browser.evaluate(f"{name}({text})", await_promise=True)


def intersections(browser) -> dict:
    return {name: run(browser, "intersections", test) for name, test in INTERSECTIONS.items()}


def scroll_inputs(browser) -> dict:
    """The events of scrolls by hand, with consecutive equal ones as one."""
    command = browser.client.command
    browser.evaluate("inputPage()", await_promise=True)
    for _ in range(3):
        command("Input.dispatchMouseEvent", {
            "type": "mouseWheel", "x": 50, "y": 50, "deltaX": 0, "deltaY": 100})
        time.sleep(0.2)
    wheel = browser.evaluate("inputLog.splice(0)")
    command("Emulation.setTouchEmulationEnabled", {"enabled": True})

    def touch(kind, y=None):
        points = [] if y is None else [{"x": 50, "y": y, "id": 1}]
        command("Input.dispatchTouchEvent", {"type": kind, "touchPoints": points})

    touch("touchStart", 150)
    for step in range(1, 7):
        touch("touchMove", 150 - step * 10)
        time.sleep(0.03)
    time.sleep(0.6)
    browser.evaluate("inputLog.push('release')")
    touch("touchEnd")
    time.sleep(0.6)
    return {"wheel": wheel, "held_finger": browser.evaluate("inputLog.splice(0)")}


def capture(chrome: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="div-observer-events-") as directory:
        page = Path(directory) / "page.html"
        page.write_text(PAGE, encoding="utf-8")
        with offsets.LinuxChrome(chrome) as browser:
            browser.load(page)
            browser.client.command("Emulation.setDeviceMetricsOverride", {
                "width": 400, "height": 300, "deviceScaleFactor": 1, "mobile": False})
            results = {
                "intersections": intersections(browser),
                "margins": [run(browser, "init", {"rootMargin": text}) for text in MARGINS],
                "scroll_margins": [run(browser, "init", {"scrollMargin": text}) for text in MARGINS],
                "thresholds": [run(browser, "init", {"threshold": list_}) for list_ in THRESHOLDS],
                "scroll_ends": {name: without_smooth_frames(name, run(
                    browser, "scrollEnds", steps, SCROLL_BOX)) for name, steps in SCROLL_ENDS.items()},
                "selectors": run(browser, "selectors", SELECTOR_TREE, QUERIES, MATCHES, CLOSEST),
                "custom_event": run(browser, "customEvent"),
            }
            results["scroll_inputs"] = scroll_inputs(browser)
        for scale in SCALES:
            with ZoomedChrome(chrome, scale) as browser:
                browser.load(page)
                results[f"intersections_at_{scale}"] = intersections(browser)
        return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    arguments = parser.parse_args()
    chrome = arguments.chrome.resolve()
    first, second = capture(chrome), capture(chrome)
    if first != second:
        print("the two runs differ:")
        for part in first:
            if first[part] != second[part]:
                print(part, json.dumps(first[part]), json.dumps(second[part]), sep="\n")
        return 1
    document = {
        "schema": "observer-events-v1",
        "chromium": "147.0.7727.50",
        "chrome_sha256": hashlib.sha256(chrome.read_bytes()).hexdigest(),
        "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "platform": "linux",
        "viewport": [400, 300],
        "scales": SCALES,
        "cases": INTERSECTIONS,
        "margin_texts": MARGINS,
        "threshold_lists": THRESHOLDS,
        "scroll_box": SCROLL_BOX,
        "scroll_steps": SCROLL_ENDS,
        "selector_input": {"queries": QUERIES, "matches": MATCHES, "closest": CLOSEST},
        "chromium_results": first,
    }
    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8",
                                newline="\n")
    print(f"wrote {arguments.output}, two equal runs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
