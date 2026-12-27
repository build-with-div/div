#!/usr/bin/env python3
"""Record how pinned Chromium pans with a finger, animates `scroll-behavior`,
reveals the caret, and reports hover and focus after the document changes.

Runs on Linux with Chrome-for-Testing 147.0.7727.50, over a CDP pipe:

    unshare --user --map-root-user --net \\
        python3 tools/qualification/capture_touch_and_caret_oracle.py --chrome PATH

Each group is a page (a list of elements) and scenarios (lists of steps).
Everything a replay needs is in the output, one file per group in
`tests/fidelity/fixtures/touch-and-caret-v1`. After every step two frames
pass, and the record has the events, the scroll offsets, the hovered elements,
the focused element and the values of the text controls. Every scenario runs
twice and the capture fails unless both agree. The `curves` group samples
offsets at animation frames instead: its times differ from run to run, so all
its runs are kept.
"""
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/touch-and-caret-v1"
VERSION = "147.0.7727.50"
VIEWPORT = (800, 600)
FRAMES = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))"

BOX = "position:absolute;box-sizing:border-box;margin:0;"
HIDE = "scrollbar-width:none;"


def box(name, parent, x, y, width, height, style="", tag="div", attributes=None, text=None):
    """One element: `[id, parent, tag, style, attributes, text]`."""
    css = f"{BOX}left:{x}px;top:{y}px;width:{width}px;height:{height}px;{style}"
    return [name, parent, tag, css, attributes or {}, text]


POINTER_EVENTS = [
    "pointerover", "pointerenter", "pointerdown", "pointermove", "pointerup",
    "pointercancel", "pointerout", "pointerleave", "gotpointercapture",
    "lostpointercapture", "mouseover", "mouseenter", "mousedown", "mousemove",
    "mouseup", "mouseout", "mouseleave", "click",
]
FOCUS_EVENTS = ["focus", "blur", "focusin", "focusout", "change", "input"]

TOUCH_PAGE = [
    box("spacer", "body", 0, 0, 1200, 2000),
    box("outer", "body", 20, 20, 200, 200, HIDE + "overflow:auto"),
    box("outerContent", "outer", 0, 0, 600, 900),
    box("inner", "outerContent", 20, 20, 120, 120, HIDE + "overflow:auto"),
    box("innerContent", "inner", 0, 0, 400, 400),
    box("contain", "body", 240, 20, 150, 150,
        HIDE + "overflow:auto;overscroll-behavior:contain"),
    box("containContent", "contain", 0, 0, 150, 400),
    box("none", "body", 410, 20, 150, 150, HIDE + "overflow:auto;overscroll-behavior-y:none"),
    box("noneContent", "none", 0, 0, 400, 400),
    box("fits", "body", 580, 20, 150, 150,
        HIDE + "overflow:auto;overscroll-behavior:contain"),
    box("fitsContent", "fits", 0, 0, 100, 100),
    box("plain", "body", 20, 240, 200, 200, HIDE + "overflow:auto"),
    box("plainContent", "plain", 0, 0, 600, 900),
    box("act", "plainContent", 20, 20, 150, 150),
    box("btn", "body", 240, 240, 100, 40, tag="button", text="b"),
    box("area", "body", 360, 240, 150, 80,
        HIDE + "font:16px/20px monospace;padding:0;border:0", tag="textarea",
        text="\n".join(f"line {n}" for n in range(12))),
    box("range", "body", 540, 240, 160, 20, tag="input", attributes={"type": "range"}),
    box("clipped", "body", 240, 340, 100, 100, "overflow:hidden"),
    box("clippedContent", "clipped", 0, 0, 100, 400),
    box("wide", "body", 360, 340, 150, 100, HIDE + "overflow-x:auto;overflow-y:hidden"),
    box("wideContent", "wide", 0, 0, 600, 100),
]


def pan(x, y, moves, end=True):
    """A finger that goes down at a point and moves by each of `moves`."""
    steps = [["touch", "start", x, y]]
    steps += [["touch", "move", x + dx, y + dy] for dx, dy in moves]
    if end:
        steps.append(["touch", "end"])
    return steps


UP = [(0, -30), (0, -60)]
LEFT = [(-30, 0), (-60, 0)]
DIAGONAL = [(-30, -30), (-60, -60)]


def touch_scenarios():
    scenarios = {
        "slop_vertical": pan(80, 80, [(0, -5), (0, -10), (0, -14), (0, -15), (0, -16), (0, -20),
                                      (0, -40)]),
        "slop_horizontal": pan(80, 80, [(-5, 0), (-10, 0), (-15, 0), (-16, 0), (-20, 0), (-40, 0)]),
        "slop_down": [["scrollTo", "inner", 0, 100]]
        + pan(80, 80, [(0, 10), (0, 15), (0, 16), (0, 20), (0, 40)]),
        "slop_diagonal": pan(80, 80, [(-8, -8), (-11, -11), (-12, -12), (-20, -20)]),
        "one_big_move": pan(80, 80, [(0, -60), (0, -61)]),
        "fractional": pan(80, 80, [(0, -20.25), (0, -30.5), (0, -40.6)]),
        "rail_vertical": pan(80, 80, [(-4, -30), (-10, -60), (-60, -65)]),
        "rail_horizontal": pan(80, 80, [(-30, -4), (-60, -10), (-65, -60)]),
        "diagonal": pan(80, 80, DIAGONAL),
        "back_and_forth": pan(80, 80, [(0, -40), (0, -80), (0, -40), (0, 0), (0, 40)]),
        "chain_at_end": [["scrollTo", "inner", 0, 280]] + pan(80, 80, UP),
        "chain_mid_gesture": [["scrollTo", "inner", 0, 260]]
        + pan(80, 80, [(0, -30), (0, -50), (0, -70), (0, -50)]),
        "chain_other_axis": [["scrollTo", "inner", 0, 280]] + pan(80, 80, DIAGONAL),
        "chain_to_root": [["scrollTo", "inner", 0, 280], ["scrollTo", "outer", 0, 700]]
        + pan(80, 80, UP),
        "contain": [["scrollTo", "contain", 0, 250]] + pan(300, 80, UP),
        "contain_horizontal": pan(300, 80, LEFT),
        "contain_start": pan(300, 80, [(0, 30), (0, 60)]),
        "contain_mid": [["scrollTo", "contain", 0, 240]] + pan(300, 80, UP),
        "none_vertical": [["scrollTo", "none", 0, 250]] + pan(480, 80, UP),
        "none_horizontal": [["scrollTo", "none", 250, 0]] + pan(480, 80, LEFT),
        "contain_fits": pan(640, 80, UP),
        "root": pan(700, 400, UP),
        "root_diagonal": pan(700, 400, DIAGONAL),
        "clipped": pan(290, 390, UP),
        "wide_vertical": pan(430, 390, UP),
        "wide_horizontal": pan(430, 390, LEFT),
        "textarea": pan(430, 280, UP),
        "textarea_chain": [["scrollTo", "area", 0, 160]] + pan(430, 280, UP),
        "button": pan(290, 260, UP),
        "button_small_move": pan(290, 260, [(0, -8), (0, 0)]),
        "range_horizontal": pan(620, 250, [(-20, 0), (-40, 0)]),
        "range_vertical": pan(620, 250, UP),
        "prevent_pointerdown": [["prevent", "pointerdown"]] + pan(80, 80, UP),
        "prevent_pointermove": [["prevent", "pointermove"]] + pan(80, 80, UP),
        "remove_target": pan(80, 80, [(0, -30)], end=False)
        + [["remove", "innerContent"], ["touch", "move", 80, 40], ["touch", "end"]],
        "capture": [["capture", "innerContent"]] + pan(80, 80, UP),
        "cancel": pan(80, 80, UP, end=False) + [["touch", "cancel"]],
        "scroller_none": [["style", "plain", "touch-action", "none"]] + pan(100, 340, UP),
        "outside_none": [["style", "outer", "touch-action", "none"]] + pan(80, 80, UP),
        "outside_none_chain": [["style", "outer", "touch-action", "none"],
                               ["scrollTo", "inner", 0, 280]] + pan(80, 80, UP),
        "body_none": [["style", "body", "touch-action", "none"]] + pan(100, 340, UP),
        "nested_actions": [["style", "plainContent", "touch-action", "pan-x"],
                           ["style", "act", "touch-action", "pan-y"]] + pan(100, 340, UP),
    }
    for action in ["none", "auto", "manipulation", "pan-x", "pan-y", "pan-up", "pan-down",
                   "pan-left", "pan-right", "pinch-zoom", "pan-x pinch-zoom", "pan-x pan-up"]:
        setup = [["style", "act", "touch-action", action], ["scrollTo", "plain", 10, 10]]
        name = action.replace(" ", "_").replace("-", "_")
        scenarios[f"action_{name}_up"] = setup + pan(100, 340, UP)
        scenarios[f"action_{name}_down"] = setup + pan(100, 340, [(0, 30), (0, 60)])
        scenarios[f"action_{name}_left"] = setup + pan(100, 340, LEFT)
        scenarios[f"action_{name}_right"] = setup + pan(100, 340, [(30, 0), (60, 0)])
        scenarios[f"action_{name}_diagonal"] = setup + pan(100, 340, DIAGONAL)
    fingers = [["touches", "start", [[1, 80, 80]]], ["touches", "start", [[1, 80, 80], [2, 110, 80]]],
               ["touches", "move", [[1, 80, 50], [2, 110, 50]]],
               ["touches", "move", [[1, 80, 30], [2, 110, 30]]]]
    scenarios["two_fingers"] = fingers + [["touches", "end", [[2, 110, 30]]],
                                          ["touches", "move", [[2, 110, 10]]], ["touches", "end", []]]
    scenarios["second_finger_in_pan"] = pan(80, 80, UP, end=False) + [
        ["touches", "start", [[1, 80, 20], [2, 110, 80]]],
        ["touches", "move", [[1, 80, 20], [2, 110, 40]]],
        ["touches", "end", [[1, 80, 20]]], ["touches", "move", [[1, 80, 10]]], ["touches", "end", []]]
    for name, style in {"hidden": "overflow:hidden", "clip": "overflow:clip",
                        "inline": "display:inline", "static": "position:static"}.items():
        key, value = style.split(":")
        scenarios[f"none_in_{name}"] = [
            ["style", "plainContent", "touch-action", "none"], ["style", "act", key, value]
        ] + pan(100, 340, UP)
        scenarios[f"none_on_{name}"] = [
            ["style", "act", "touch-action", "none"], ["style", "act", key, value]
        ] + pan(100, 340, UP)
        scenarios[f"none_outside_{name}"] = [
            ["style", "plain", "touch-action", "none"], ["style", "plainContent", key, value]
        ] + pan(100, 340, UP)
    scenarios["none_outside_fitting"] = [
        ["style", "plainContent", "touch-action", "none"], ["style", "act", "overflow", "auto"]
    ] + pan(100, 340, UP)
    for name, action in {"fits": "manipulation", "body": "pan-x", "html": "none"}.items():
        scenarios[f"root_{name}_{action}"] = [["style", name, "touch-action", action]] + pan(
            700, 400, UP)
    scenarios["focused_area"] = [["focus", "area"]] + pan(430, 280, UP)
    scenarios["disabled_button"] = [["attribute", "btn", "disabled", ""]] + pan(290, 260, UP)
    scenarios["disabled_range"] = [["attribute", "range", "disabled", ""]] + pan(620, 250, LEFT)
    # The direction is decided once, at the start of the gesture.
    scenarios["action_pan_up_then_back"] = [
        ["style", "act", "touch-action", "pan-up"], ["scrollTo", "plain", 10, 10]
    ] + pan(100, 340, [(0, -30), (0, 0), (0, 60)])
    scenarios["action_pan_y_after_horizontal"] = [
        ["style", "act", "touch-action", "pan-y"], ["scrollTo", "plain", 10, 10]
    ] + pan(100, 340, [(-30, 0), (-30, -30), (-30, -60)])
    return scenarios


def fling_scenarios():
    """What a fling moves; every fast one reaches a limit, so no time is in the result."""
    up, wait = ["flick", 80, 130, 0, -2000], ["wait", 2500]
    held = {f"hold_{ms}": [["flick", 80, 130, 0, -2000, ms], wait]
            for ms in [15, 30, 45, 60, 63, 66, 69, 72, 75, 78, 81, 90, 100]}
    # Uneven speeds: how far a fling goes tells the speed Chromium found.
    paths = {
        "faster": [2, 4, 8, 12, 16, 20], "slower": [20, 16, 12, 8, 4, 2], "long": [10] * 15,
        "sudden": [2, 2, 2, 2, 20, 20], "braked": [20, 20, 20, 2, 2, 2], "two": [20, 20],
        "one": [40], "bump": [5, 20, 5, 20, 5, 20], "long_faster": [2] * 10 + [16] * 5,
        "long_slower": [16] * 10 + [4] * 5, "three": [20, 20, 20], "turn": [20, 20, 20, -5, -5],
    }
    tall = ["style", "outerContent", "height", "9000px"]
    return {
        **held,
        **{f"path_{name}": [tall, ["path", 40, 210, steps], wait]
           for name, steps in paths.items()},
        "inner": [up, wait],
        "chain_at_end": [["scrollTo", "inner", 0, 280], up, wait],
        "contain": [["scrollTo", "contain", 0, 240], ["flick", 300, 160, 0, -2000], wait],
        "horizontal": [["flick", 130, 80, -2000, 0], wait],
        "rail": [["flick", 130, 130, -400, -2000], wait],
        "diagonal": [["flick", 130, 130, -1900, -2000], wait],
        "pan_x_action": [["style", "innerContent", "touch-action", "pan-x"],
                         ["flick", 130, 130, -2000, -1800], wait],
        "tap_stops": [["style", "outerContent", "height", "9000px"],
                      ["flick", 40, 210, 0, -2500], ["wait", 200], ["tap", 40, 100], ["mark"],
                      ["wait", 500], ["moved"]],
        "press_stops": [["style", "outerContent", "height", "9000px"],
                        ["flick", 40, 210, 0, -2500], ["wait", 200], ["touch", "start", 40, 100],
                        ["mark"], ["wait", 500], ["moved"], ["touch", "end"]],
        "script_during": [["style", "outerContent", "height", "9000px"],
                          ["flick", 40, 210, 0, -2500], ["wait", 200],
                          ["scrollTo", "outer", 0, 20], ["mark"], ["wait", 1500], ["moved"]],
        "slow": [["flick", 80, 130, 0, -270], ["mark"], wait, ["moved"]],
    }


def rail_scenarios():
    """Which axis a nearly straight pan keeps to, and when it stops keeping to it."""
    scenarios = {}
    for side in [0, 4, 8, 10, 12, 14, 15, 16, 17, 18, 20, 24, 28, 30, 31, 32, 33, 34, 36, 40]:
        scenarios[f"first_{side}"] = pan(140, 140, [(-side, -40), (-side - 1, -41)])
        scenarios[f"first_across_{side}"] = pan(140, 140, [(-40, -side), (-41, -side - 1)])
    for side in [29, 29.75, 29.8, 29.85, 29.9, 29.95, 29.98, 30.05]:
        scenarios[f"first_{side}"] = pan(140, 140, [(-side, -40)])
        scenarios[f"first_twice_{side}"] = pan(140, 140, [(-side * 2, -80)])

    for side, ahead in [(30, 60), (30, 100), (40, 100), (29, 100), (60, 120)]:
        scenarios[f"first_big_{side}_{ahead}"] = pan(140, 140, [(-side, -ahead)])

    def then(name, *steps, first=((0, -40),)):
        """A pan that starts straight, then goes on by `(dx, dy, times)`."""
        moves, (x, y) = list(first), first[-1]
        for dx, dy, times in steps:
            for _ in range(times):
                x, y = x - dx, y - dy
                moves.append((x, y))
        scenarios[name] = pan(140, 140, moves)

    then("across_by_1", (1, 0, 60))
    then("across_by_7", (7, 0, 9))
    then("across_after_more", (0, 60, 1), (1, 0, 60))
    then("across_after_side", (1, 0, 60), first=((-20, -40),))
    then("across_and_back", (10, 0, 1), (-10, 0, 1), (10, 0, 1), (-10, 0, 1), (10, 0, 1),
         (-10, 0, 1), (10, 0, 1), (-10, 0, 1), (10, 0, 1), (-10, 0, 1), (10, 0, 1))
    then("across_then_ahead", (10, 0, 4), (0, 10, 4), (10, 0, 4))
    then("released_then_ahead", (10, 0, 6), (1, 5, 10))
    for ahead in [1, 2, 3, 4, 5, 6, 7, 7.5, 8, 9, 10]:
        then(f"across_{ahead}", (10, ahead, 10))
        then(f"back_{ahead}", (10, -ahead, 10), first=((0, -100),))
    for side in [40, 44, 45, 46, 46.3, 46.4, 46.5, 46.6, 46.7, 46.8, 46.9, 47, 48, 50, 60, 80]:
        then(f"at_once_{side}", (side, 0, 1), (1, 0, 2))
        then(f"at_once_with_5_{side}", (side, 5, 1), (1, 0, 2))
    for slope in [(4, 5), (3, 5), (2, 5), (1, 5), (9, 10)]:
        scenarios["slope_{}_{}".format(*slope)] = pan(
            140, 140, [(-slope[0] * n, -slope[1] * n) for n in range(1, 12)])
    return scenarios


CARET_PAGE = [
    box("spacer", "body", 0, 0, 1600, 2400),
    box("area", "body", 140, 325, 120, 40, "font:16px/20px monospace;padding:0;border:1px solid",
        tag="textarea", text="one"),
    box("box", "body", 300, 300, 200, 100, HIDE + "overflow:auto"),
    box("boxContent", "box", 0, 0, 800, 600),
    box("field", "boxContent", 300, 400, 150, 24, "font:16px/20px monospace;padding:0;border:1px solid",
        tag="input", attributes={"value": "text"}),
    box("clip", "body", 540, 300, 200, 100, "overflow:hidden"),
    box("clipContent", "clip", 0, 0, 800, 600),
    box("clipField", "clipContent", 300, 400, 150, 24,
        "font:16px/20px monospace;padding:0;border:1px solid", tag="input",
        attributes={"value": "text"}),
    box("tall", "body", 40, 700, 300, 900, "font:16px/20px monospace;padding:0;border:0",
        tag="textarea", text="\n".join(f"line {n}" for n in range(40))),
    box("wide", "body", 100, 1700, 1300, 24, "font:16px/20px monospace;padding:0;border:0",
        tag="input", attributes={"value": "0123456789" * 12}),
    box("padded", "body", 300, 1800, 200, 100, HIDE + "overflow:auto;scroll-padding:20px"),
    box("paddedContent", "padded", 0, 0, 800, 600),
    box("paddedField", "paddedContent", 300, 400, 150, 24,
        "font:16px/20px monospace;padding:0;border:1px solid;scroll-margin:7px", tag="input",
        attributes={"value": "text"}),
]


def caret_scenarios():
    def away(name, *scrolls):
        steps = [["focus", name]]
        return steps + [["scrollTo", *scroll] for scroll in scrolls]

    scenarios = {}
    keys = {
        "type": ["key", "a"], "space": ["key", " "], "backspace": ["key", "Backspace"],
        "left": ["key", "ArrowLeft"], "forward": ["key", "ArrowRight"], "home": ["key", "Home"],
        "extend": ["key", "Shift+ArrowLeft"], "all": ["key", "Control+a"],
        "undo": ["key", "Control+z"], "escape": ["key", "Escape"], "shift": ["key", "Shift"],
        "copy": ["key", "Control+c"], "set_value": ["value", "FIELD", "other"],
        "select_range": ["select", "FIELD", 0, 2], "compose": ["compose", "ab"],
        "delete_nothing": ["key", "Delete"],
    }
    for name, action in keys.items():
        action = ["field" if part == "FIELD" else part for part in action]
        scenarios[f"field_{name}"] = [["select", "field", 2, 2]] + away("field", ("box", 0, 0)) + [
            action]
        action = ["area" if part == "field" else part for part in action]
        scenarios[f"area_{name}"] = [["select", "area", 2, 2]] + away("area", ("body", 0, 1000)) + [
            action]
    scenarios.update({
        "area_enter": away("area", ("body", 0, 1000)) + [["key", "Enter"], ["key", "Enter"]],
        "area_below": away("area", ("body", 0, 0)) + [["style", "area", "top", "900px"],
                                                      ["key", "a"]],
        "area_right": away("area", ("body", 0, 0)) + [["style", "area", "left", "1000px"],
                                                      ["key", "a"]],
        "area_partly": away("area", ("body", 0, 340)) + [["key", "a"]],
        "area_partly_below": [["style", "area", "top", "590px"], ["focus", "area"],
                              ["scrollTo", "body", 0, 0], ["key", "a"]],
        "field_partly": away("field", ("box", 200, 310)) + [["key", "a"]],
        "field_root_away": away("field", ("body", 0, 500)) + [["key", "a"]],
        "field_both_away": away("field", ("box", 0, 0), ("body", 0, 1500)) + [["key", "a"]],
        "field_right": away("field", ("box", 600, 500)) + [["key", "a"]],
        "clip": away("clipField", ("clip", 0, 0)) + [["key", "a"]],
        "padded": away("paddedField", ("padded", 0, 0)) + [["key", "a"]],
        "padded_right": away("paddedField", ("padded", 600, 500)) + [["key", "a"]],
        "tall_top": [["focus", "tall"], ["select", "tall", 0, 0], ["scrollTo", "body", 0, 1200],
                     ["key", "a"]],
        "tall_bottom": [["focus", "tall"], ["select", "tall", 280, 280],
                        ["scrollTo", "body", 0, 300], ["key", "a"], ["key", "ArrowUp"]],
        "tall_down": [["focus", "tall"], ["select", "tall", 180, 180], ["scrollTo", "body", 0, 520]]
        + [["key", "ArrowDown"]] * 6,
        "wide_end": [["focus", "wide"], ["scrollTo", "body", 0, 1300], ["key", "End"], ["key", "a"],
                     ["key", "Home"], ["key", "a"]],
        "smooth_box": [["style", "box", "scroll-behavior", "smooth"]]
        + away("field", ("box", 0, 0, "instant")) + [["key", "a"], ["wait", 1000]],
        "undo_far": [["focus", "area"], ["key", "a"], ["scrollTo", "body", 0, 1000],
                     ["key", "Control+z"]],
        "undo_moves": [["focus", "area"], ["key", "a"], ["key", "b"], ["key", "End"],
                       ["scrollTo", "body", 0, 1000], ["key", "Control+z"], ["wait", 100]],
        "same_place": away("field", ("box", 0, 0)) + [["key", "ArrowLeft"], ["key", "Home"]],
        "page_down": [["focus", "tall"], ["select", "tall", 0, 0], ["scrollTo", "body", 0, 1200],
                      ["key", "PageDown"], ["key", "PageUp"]],
        "blocked": away("area", ("body", 0, 1000)) + [["prevent", "beforeinput"], ["key", "a"]],
        "readonly": [["attribute", "area", "readonly", ""]] + away("area", ("body", 0, 1000))
        + [["key", "a"], ["key", "ArrowLeft"]],
    })
    return scenarios


HOVER_PAGE = [
    box("spacer", "body", 0, 0, 780, 2000),
    box("under", "body", 20, 20, 200, 200),
    box("a", "under", 20, 20, 100, 100),
    box("aa", "a", 20, 20, 50, 50),
    box("b", "body", 300, 20, 100, 100),
    box("scroller", "body", 20, 300, 200, 200, HIDE + "overflow:auto"),
    box("content", "scroller", 0, 0, 200, 600),
    box("top", "content", 0, 0, 200, 150),
    box("bottom", "content", 0, 150, 200, 450),
    ["flow", "body", "div", "position:absolute;left:300px;top:300px;width:200px", {}, None],
    ["first", "flow", "div", "height:40px", {}, None],
    ["second", "flow", "div", "height:40px", {}, None],
    ["third", "flow", "div", "height:40px", {}, None],
    box("menu", "body", 300, 20, 100, 100, "display:none"),
    box("btn", "body", 600, 20, 100, 40, tag="button", text="b"),
]


def hover_scenarios():
    at_aa = [["mouse", "move", 70, 70]]
    held = at_aa + [["mouse", "down", 70, 70]]
    changes = {
        "remove": ["remove", "aa"],
        "remove_parent": ["remove", "a"],
        "remove_under": ["remove", "under"],
        "hide": ["style", "aa", "display", "none"],
        "invisible": ["style", "aa", "visibility", "hidden"],
        "no_pointer": ["style", "aa", "pointer-events", "none"],
        "move_away": ["style", "a", "left", "150px"],
        "transform": ["style", "a", "transform", "translateX(150px)"],
        "cover": ["style", "b", "left", "20px"],
        "same_box": ["style", "aa", "width", "60px"],
        "color": ["style", "aa", "background-color", "red"],
        "reparent": ["append", "aa", "b"],
        "back": ["append", "aa", "a"],
        "text": ["text", "aa", "words"],
        "hide_under": ["style", "under", "display", "none"],
        "opacity": ["style", "a", "opacity", "0.5"],
        "clip_path": ["style", "a", "clip-path", "inset(60px)"],
        "clip": ["style", "a", "overflow", "hidden"],
        "elsewhere": ["both", ["style", "aa", "pointer-events", "none"],
                      ["style", "b", "left", "310px"]],
        "elsewhere_color": ["both", ["style", "aa", "pointer-events", "none"],
                            ["style", "b", "background-color", "red"]],
        "elsewhere_scroll": ["both", ["style", "aa", "pointer-events", "none"],
                             ["scrollTo", "scroller", 0, 10]],
        "resize_inside": ["both", ["style", "aa", "pointer-events", "none"],
                          ["style", "aa", "width", "60px"]],
        "inert": ["attribute", "a", "inert", ""],
    }
    scenarios = {}
    for name, change in changes.items():
        after = ["mouse", "move", 71, 71]
        scenarios[name] = at_aa + [change, after]
        scenarios[f"held_{name}"] = held + [change, after, ["mouse", "up", 71, 71]]
    scenarios.update({
        "z_index": [["style", "menu", "display", "block"], ["mouse", "move", 350, 60],
                    ["style", "b", "z-index", "1"], ["mouse", "move", 351, 60]],
        "scroll_back": [["mouse", "move", 100, 400], ["both", ["scrollTo", "scroller", 0, 100],
                                                      ["scrollTo", "scroller", 0, 0]]],
        "show_menu": [["mouse", "move", 350, 60], ["style", "menu", "display", "block"],
                      ["style", "menu", "display", "none"]],
        "no_mouse_yet": [["remove", "aa"], ["style", "b", "left", "20px"]],
        "flow_remove": [["mouse", "move", 350, 360], ["remove", "first"], ["remove", "second"]],
        "flow_grow": [["mouse", "move", 350, 360], ["style", "first", "height", "80px"]],
        "scroll_script": [["mouse", "move", 100, 400], ["scrollTo", "scroller", 0, 100]],
        "scroll_wheel": [["mouse", "move", 100, 400], ["wheel", 100, 400, 0, 100]],
        "scroll_root": [["mouse", "move", 100, 400], ["scrollTo", "body", 0, 150]],
        "held_scroll": [["mouse", "move", 100, 400], ["mouse", "down", 100, 400],
                        ["scrollTo", "scroller", 0, 100], ["mouse", "up", 100, 400]],
        "move_between_changes": at_aa + [["remove", "aa"], ["mouse", "move", 350, 60],
                                         ["remove", "b"], ["mouse", "move", 351, 60]],
        "disable_button": [["mouse", "move", 650, 40], ["attribute", "btn", "disabled", ""],
                           ["mouse", "move", 651, 40]],
        "after_tap": [["touch", "start", 70, 70], ["touch", "end"], ["remove", "aa"]],
        "two_changes": at_aa + [["both", ["remove", "aa"], ["style", "b", "left", "20px"]]],
        "there_and_back": at_aa + [["both", ["style", "a", "left", "150px"],
                                    ["style", "a", "left", "20px"]]],
        "removed_on_down": [["mouse", "move", 70, 70], ["removeOn", "pointerdown", "aa"],
                            ["mouse", "down", 70, 70], ["mouse", "up", 70, 70]],
        "removed_on_click": [["mouse", "move", 70, 70], ["removeOn", "click", "aa"],
                             ["mouse", "down", 70, 70], ["mouse", "up", 70, 70]],
    })
    return scenarios


REMOVAL_PAGE = [
    box("outer", "body", 20, 20, 300, 200, attributes={"tabindex": "0"}),
    box("parent", "outer", 0, 0, 200, 150),
    box("child", "parent", 10, 10, 100, 24, tag="input", attributes={"value": "text"}),
    box("sibling", "parent", 10, 50, 100, 24, tag="button", text="s"),
    box("inside", "sibling", 0, 0, 10, 10, attributes={"tabindex": "0"}),
    box("other", "body", 400, 20, 100, 24, tag="input", attributes={"value": "text"}),
    box("away", "body", 400, 100, 100, 100),
]


def removal_scenarios():
    scenarios = {}
    for name in ["child", "sibling", "inside"]:
        focus = [["focus", name]]
        scenarios.update({
            f"{name}_remove": focus + [["remove", name], ["focus", "other"]],
            f"{name}_remove_parent": focus + [["remove", "parent"]],
            f"{name}_clear": focus + [["clear", "parent"]],
            f"{name}_move": focus + [["append", name, "away"], ["focus", "other"]],
            f"{name}_replace": focus + [["replace", name, "away"]],
            f"{name}_hide": focus + [["style", name, "display", "none"], ["focus", "other"]],
            f"{name}_hide_parent": focus + [["style", "parent", "display", "none"]],
        })
    scenarios.update({
        "typed_remove": [["focus", "child"], ["key", "a"], ["remove", "child"]],
        "typed_blur": [["focus", "child"], ["key", "a"], ["focus", "other"]],
        "disable": [["focus", "child"], ["attribute", "child", "disabled", ""]],
        "outer_remove_child": [["focus", "outer"], ["remove", "parent"]],
        "focus_in_focusout": [["focus", "child"], ["focusOn", "focusout", "other"],
                              ["remove", "child"]],
        "focus_in_blur": [["focus", "child"], ["focusOn", "blur", "other"], ["remove", "child"]],
        "remove_in_blur": [["focus", "child"], ["removeOn", "blur", "child"], ["focus", "other"]],
        "remove_twice": [["focus", "child"], ["removeOn", "focusout", "parent"],
                         ["remove", "child"]],
    })
    return scenarios


SMOOTH_PAGE = [
    box("spacer", "body", 0, 0, 780, 4000),
    box("smooth", "body", 20, 20, 200, 200, HIDE + "overflow:auto;scroll-behavior:smooth"),
    box("content", "smooth", 0, 0, 3000, 8000),
    box("nested", "content", 50, 400, 150, 150, HIDE + "overflow:auto"),
    box("nestedContent", "nested", 0, 0, 400, 600),
    box("field", "nestedContent", 20, 300, 80, 24, "border:0;padding:0", tag="input"),
    box("plain", "body", 300, 20, 200, 200, HIDE + "overflow:auto"),
    box("plainContent", "plain", 0, 0, 3000, 8000),
    box("target", "plainContent", 50, 1000, 20, 20),
]


def smooth_scenarios():
    done = ["wait", 1500]
    return {
        # The first record of a step is two frames in; `wait` is long after.
        "auto_is_smooth": [["scrollTo", "smooth", 0, 300], done],
        "instant": [["scrollTo", "smooth", 0, 300, "instant"], done],
        "smooth_on_plain": [["scrollTo", "plain", 0, 300, "smooth"], done],
        "auto_on_plain": [["scrollTo", "plain", 0, 300, "auto"], done],
        "scroll_top": [["scrollTop", "smooth", 300], done],
        "scroll_by": [["scrollBy", "smooth", 40, 300], done],
        "scroll_by_twice": [["both", ["scrollBy", "smooth", 0, 300], ["scrollBy", "smooth", 0, 300]],
                            done],
        "scroll_to_twice": [["both", ["scrollTo", "smooth", 0, 300], ["scrollTo", "smooth", 0, 100]],
                            done],
        "instant_cancels": [["both", ["scrollTo", "smooth", 0, 300],
                             ["scrollTo", "smooth", 0, 50, "instant"]], done],
        "same_place_cancels": [["both", ["scrollTo", "smooth", 0, 300],
                                ["scrollTo", "smooth", 0, 0, "instant"]], done],
        "into_view": [["scrollIntoView", "nested", None], done],
        "into_view_instant": [["scrollIntoView", "nested", "instant"], done],
        "into_view_nested": [["scrollIntoView", "field", None], done],
        "into_view_smooth": [["scrollIntoView", "target", "smooth"], done],
        "into_view_plain": [["scrollIntoView", "target", None], done],
        "focus": [["focus", "field", "scroll"], done],
        "clamped": [["scrollTo", "smooth", 0, 90000], done],
        "root_from_body": [["style", "body", "scroll-behavior", "smooth"],
                           ["scrollTo", "body", 0, 500], done],
        "root_from_html": [["style", "html", "scroll-behavior", "smooth"],
                           ["scrollTo", "body", 0, 500], done],
        "wheel_during": [["both", ["scrollTo", "smooth", 0, 1000]], ["wheel", 100, 100, 0, 100],
                         done],
        "touch": pan(100, 100, UP),
        "remove_property": [["scrollTo", "smooth", 0, 300],
                            ["style", "smooth", "scroll-behavior", "auto"], done],
    }


GROUPS = {
    "touch": (TOUCH_PAGE, touch_scenarios, POINTER_EVENTS, True),
    "flings": (TOUCH_PAGE, fling_scenarios, POINTER_EVENTS, True),
    "rails": (TOUCH_PAGE, rail_scenarios, [], True),
    "caret": (CARET_PAGE, caret_scenarios, [], False),
    "hover": (HOVER_PAGE, hover_scenarios, POINTER_EVENTS, False),
    "removal": (REMOVAL_PAGE, removal_scenarios, FOCUS_EVENTS, False),
    "smooth": (SMOOTH_PAGE, smooth_scenarios, [], True),
}

SETUP = r"""
(spec, events) => {
  document.open();
  document.write('<!doctype html><title></title><body></body>');
  document.close();
  document.body.style.cssText = 'margin:0';
  const nodes = window.nodes = {body: document.body, html: document.documentElement};
  for (const [name, parent, tag, style, attributes, text] of spec) {
    const node = document.createElement(tag);
    node.id = name;
    node.style.cssText = style;
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    if (text !== null) node.textContent = text;
    nodes[parent].append(node);
    nodes[name] = node;
  }
  window.initial = new Map(Object.values(nodes).filter(node => node.matches('input, textarea'))
    .map(node => [node, node.value]));
  window.log = [];
  const nameOf = node => node === document ? 'document' : node === window ? 'window'
    : node ? node.id || node.nodeName.toLowerCase() : null;
  window.nameOf = nameOf;
  for (const target of [document, ...Object.values(nodes)]) {
    for (const type of events) {
      target.addEventListener(type, event => {
        if (event.eventPhase !== Event.AT_TARGET) return;
        let entry = `${type}:${nameOf(event.target)}`;
        if (event instanceof FocusEvent) {
          entry += ` related=${nameOf(event.relatedTarget)} active=${nameOf(document.activeElement)}`
            + ` connected=${event.target.isConnected}`;
        }
        window.log.push(entry);
      });
    }
  }
  window.act = action => {
    const [kind, name, ...rest] = action;
    const node = nodes[name];
    switch (kind) {
      case 'scrollTo': {
        const to = {left: rest[0], top: rest[1]};
        if (rest[2]) to.behavior = rest[2];
        (name === 'body' ? window : node).scrollTo(to); break;
      }
      case 'scrollBy': node.scrollBy(rest[0], rest[1]); break;
      case 'scrollTop': node.scrollTop = rest[0]; break;
      case 'scrollIntoView':
        node.scrollIntoView(rest[0] ? {behavior: rest[0]} : {}); break;
      case 'style': node.style.setProperty(rest[0], rest[1]); break;
      case 'attribute': node.setAttribute(rest[0], rest[1]); break;
      case 'remove': node.remove(); break;
      case 'clear': node.replaceChildren(); break;
      case 'append': nodes[rest[0]].append(node); break;
      case 'replace': node.replaceWith(nodes[rest[0]]); break;
      case 'text': node.textContent = rest[0]; break;
      case 'focus': node.focus(rest[0] === 'scroll' ? {} : {preventScroll: true}); break;
      case 'value': node.value = rest[0]; break;
      case 'select': node.setSelectionRange(rest[0], rest[1]); break;
      case 'prevent': window.addEventListener(name, event => event.preventDefault(), true); break;
      case 'capture':
        node.addEventListener('pointerdown', event => node.setPointerCapture(event.pointerId));
        break;
      case 'removeOn': case 'focusOn':
        window.addEventListener(name, () => kind === 'removeOn' ? nodes[rest[0]].remove()
          : nodes[rest[0]].focus({preventScroll: true}), {capture: true, once: true});
        break;
      case 'mark': window.marked = JSON.stringify(window.places()); break;
      case 'moved': window.log.push(window.marked === JSON.stringify(window.places()) ? 'still'
        : 'moved'); break;
      case 'both': [name, ...rest].forEach(window.act); break;
      default: throw new Error(`unknown action ${kind}`);
    }
  };
  window.take = () => {
    const offsets = {};
    if (scrollX || scrollY) offsets.body = [scrollX, scrollY];
    for (const [name, node] of Object.entries(nodes)) {
      if (name !== 'body' && name !== 'html' && (node.scrollLeft || node.scrollTop)) {
        offsets[name] = [node.scrollLeft, node.scrollTop];
      }
    }
    const values = {};
    for (const [name, node] of Object.entries(nodes)) {
      if (window.initial.has(node) && node.value !== window.initial.get(node)) {
        values[name] = node.value;
      }
    }
    const taken = {
      events: window.log.splice(0), offsets,
      hovered: Object.entries(nodes).filter(([, node]) => node.matches(':hover'))
        .map(([name]) => name).filter(name => name !== 'html' && name !== 'body'),
      focused: nameOf(document.activeElement), values,
    };
    return JSON.stringify(taken);
  };
  window.places = () => Object.values(nodes).map(node => [node.scrollLeft, node.scrollTop]);
  window.sample = (action, ms) => new Promise(done => {
    const samples = [];
    const node = nodes[action[1]];
    const start = document.timeline.currentTime;
    window.act(action);
    const read = () => name === 'body' ? [scrollX, scrollY] : [node.scrollLeft, node.scrollTop];
    const name = action[1];
    const frame = now => {
      samples.push([now - start, ...read()]);
      if (now - start < ms) requestAnimationFrame(frame); else done(JSON.stringify(samples));
    };
    requestAnimationFrame(frame);
  });
  window.watch = name => {
    const node = nodes[name];
    window.watched = {...window.watched, [name]: []};
    const frame = now => {
      const at = name === 'body' ? [scrollX, scrollY] : [node.scrollLeft, node.scrollTop];
      window.watched[name].push([now, ...at]);
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  };
}
"""

KEYS = {
    "Backspace": ("Backspace", 8), "Delete": ("Delete", 46), "Enter": ("Enter", 13),
    "Escape": ("Escape", 27), "Shift": ("ShiftLeft", 16), "Home": ("Home", 36),
    "End": ("End", 35), "PageUp": ("PageUp", 33), "PageDown": ("PageDown", 34), "ArrowLeft": ("ArrowLeft", 37), "ArrowUp": ("ArrowUp", 38),
    "ArrowRight": ("ArrowRight", 39), "ArrowDown": ("ArrowDown", 40), " ": ("Space", 32),
}
MODIFIERS = {"Alt": 1, "Control": 2, "Shift": 8}


class Browser:
    """Chrome driven over `--remote-debugging-pipe`."""

    def __init__(self, chrome, scale):
        self.work = tempfile.mkdtemp()
        to_read, self.to_write = os.pipe()
        self.from_read, from_write = os.pipe()

        def pipes():
            read_end, write_end = os.dup(to_read), os.dup(from_write)
            os.dup2(read_end, 3, inheritable=True)
            os.dup2(write_end, 4, inheritable=True)

        self.process = subprocess.Popen(
            [chrome, "--headless=new", "--no-sandbox", "--disable-gpu", "--no-first-run",
             "--disable-background-networking", "--disable-component-update", "--disable-sync",
             f"--force-device-scale-factor={scale}", "--remote-debugging-pipe",
             f"--window-size={VIEWPORT[0]},{VIEWPORT[1]}",
             f"--user-data-dir={self.work}/profile", "about:blank"],
            preexec_fn=pipes, close_fds=False, stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        os.close(to_read)
        os.close(from_write)
        self.buffer, self.next_id, self.session, self.clock = b"", 0, None, 0.0

    def call(self, method, params=None, session=None):
        self.next_id += 1
        message = {"id": self.next_id, "method": method, "params": params or {}}
        session = session or self.session
        if session:
            message["sessionId"] = session
        os.write(self.to_write, json.dumps(message).encode() + b"\0")
        while True:
            while b"\0" not in self.buffer:
                chunk = os.read(self.from_read, 1 << 16)
                if not chunk:
                    raise RuntimeError("Chrome closed the pipe")
                self.buffer += chunk
            raw, self.buffer = self.buffer.split(b"\0", 1)
            reply = json.loads(raw)
            if reply.get("id") == message["id"]:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error']}")
                return reply["result"]

    def evaluate(self, expression):
        result = self.call("Runtime.evaluate", {
            "expression": expression, "returnByValue": True, "awaitPromise": True})
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:600])
        return result["result"].get("value")

    def open(self, page, events, touch):
        self.session = None
        self.target = self.call("Target.createTarget", {"url": "about:blank"})["targetId"]
        self.session = self.call("Target.attachToTarget",
                                 {"targetId": self.target, "flatten": True})["sessionId"]
        self.call("Page.enable")
        if touch:
            self.call("Emulation.setTouchEmulationEnabled", {"enabled": True, "maxTouchPoints": 5})
        self.call("Page.bringToFront")
        self.call("Emulation.setFocusEmulationEnabled", {"enabled": True})
        self.evaluate(f"({SETUP})({json.dumps(page)}, {json.dumps(events)})")
        size = self.evaluate("[innerWidth, innerHeight, devicePixelRatio]")
        self.evaluate(FRAMES)
        self.clock = time.time()
        return size

    def shut(self):
        target, self.session = self.target, None
        self.call("Target.closeTarget", {"targetId": target})

    def touch(self, kind, x=0, y=0, after=0.1):
        """A touch event `after` seconds on the event clock after the last."""
        self.clock += after
        points = [] if kind in ("end", "cancel") else [{"x": x, "y": y, "id": 1}]
        self.call("Input.dispatchTouchEvent", {
            "type": "touch" + kind.capitalize(), "touchPoints": points, "timestamp": self.clock})

    def flick(self, x, y, speed_x, speed_y, hold=10):
        """Six moves 10 ms apart at a speed in pixels a second, then a release.
        Every event is sent at its own timestamp."""
        def at(seconds):
            time.sleep(max(0.0, self.clock + seconds - time.time()))
        self.clock = time.time() + 0.02
        at(0)
        self.touch("start", x, y, after=0)
        for index in range(1, 7):
            at(0.01)
            self.touch("move", x + speed_x * 0.01 * index, y + speed_y * 0.01 * index, after=0.01)
        at(hold / 1000)
        self.touch("end", after=hold / 1000)

    def path(self, x, y, steps):
        """Upward moves 10 ms apart by each of `steps`, then a release."""
        self.clock = time.time() + 0.02
        for index in range(len(steps) + 2):
            time.sleep(max(0.0, self.clock + 0.01 * (index > 0) - time.time()))
            kind = "start" if index == 0 else "move" if index <= len(steps) else "end"
            self.touch(kind, x, y - sum(steps[:index]), after=0.01 * (index > 0))

    def press(self, chord):
        *held, key = chord.split("+") if len(chord) > 1 else [chord]
        modifiers = sum(MODIFIERS[name] for name in held)
        if key in KEYS:
            code, number = KEYS[key]
            text = {" ": " ", "Enter": "\r"}.get(key)
        else:
            code, number = "Key" + key.upper(), ord(key.upper())
            text = key if not held else None
        event = {"key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers}
        self.call("Input.dispatchKeyEvent",
                  {"type": "keyDown" if text else "rawKeyDown", **event,
                   **({"text": text} if text else {})})
        self.call("Input.dispatchKeyEvent", {"type": "keyUp", **event})

    def step(self, action):
        kind = action[0]
        if kind == "touch":
            # The end comes a second after the last move, so nothing flings.
            self.touch(*action[1:], after=1.0 if action[1] == "end" else 0.1)
        elif kind == "flick":
            self.flick(*action[1:])
        elif kind == "path":
            self.path(*action[1:])
        elif kind == "touches":
            self.clock += 1.0 if action[1] == "end" else 0.1
            points = [{"x": x, "y": y, "id": number} for number, x, y in action[2]]
            self.call("Input.dispatchTouchEvent", {
                "type": "touch" + action[1].capitalize(), "touchPoints": points,
                "timestamp": self.clock})
        elif kind == "mouse":
            _, name, x, y = action
            held = name == "down" or (name == "move" and self.held)
            self.held = name == "down" or (self.held and name != "up")
            self.call("Input.dispatchMouseEvent", {
                "type": {"move": "mouseMoved", "down": "mousePressed", "up": "mouseReleased"}[name],
                # Chrome takes a move for a drag only if it names the button that is down.
                "x": x, "y": y, "button": "left" if held or name == "up" else "none",
                "buttons": int(held), "clickCount": int(name != "move"), "pointerType": "mouse"})
        elif kind == "wheel":
            _, x, y, dx, dy = action
            self.call("Input.dispatchMouseEvent", {
                "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy})
            time.sleep(0.6)
        elif kind == "key":
            self.press(action[1])
        elif kind == "compose":
            self.call("Input.imeSetComposition", {
                "text": action[1], "selectionStart": len(action[1]), "selectionEnd": len(action[1])})
        elif kind == "tap":
            self.clock = time.time()
            self.touch("start", *action[1:], after=0)
            self.touch("end", after=0.01)
            time.sleep(0.4)
        elif kind == "wait":
            time.sleep(action[1] / 1000)
        else:
            self.evaluate(f"act({json.dumps(action)}); 0")
            return
        if kind == "touch" and action[1] == "end":
            time.sleep(0.4)  # A tap's events come after the release.

    def close(self):
        self.process.kill()
        self.process.wait()
        shutil.rmtree(self.work, ignore_errors=True)


def run(browser, page, steps, events, touch):
    size = browser.open(page, events, touch)
    browser.held = False
    taken = []
    for action in steps:
        browser.step(action)
        browser.evaluate(FRAMES)
        taken.append({"action": action, **json.loads(browser.evaluate("take()"))})
        for key in ("events", "offsets", "hovered", "values"):
            if not taken[-1][key]:
                del taken[-1][key]
    browser.shut()
    return size, taken


def settle_smooth(taken):
    """While an animation runs the offset is a matter of time; only that it
    moved, or did not, is recorded."""
    for index, step in enumerate(taken[:-1]):
        final = taken[-1].get("offsets")
        if step.get("offsets") not in (None, final):
            step["offsets"] = "between"
    return taken


FLING_SPEEDS = [280, 300, 350, 400, 500, 700, 1000, 1300, 1600, 2000, 2300, 2600, 3000, 3400, 3800,
                4100, 5000, 6000]


def settle_flings(taken):
    """Offsets while a fling runs are a matter of time: keep the last step's
    alone, unless the page itself says whether anything moved."""
    timed = any(step["action"][0] == "moved" for step in taken)
    for step in taken if timed else taken[:-1]:
        step.pop("offsets", None)
        # How many moves come before the pan starts depends on timing.
        step["events"] = [event for event in step.get("events", []) if "pointermove" not in event]
    return taken


def scripted_curve(browser, x, y):
    """The offsets of one smooth scroll, where they change."""
    browser.open(SMOOTH_PAGE, [], True)
    samples = json.loads(browser.evaluate(f"sample(['scrollTo', 'smooth', {x}, {y}], 1600)"))
    browser.shut()
    return {"to": [x, y], "samples": changes(samples)}


def changes(samples):
    kept, last = [], None
    for sample in samples:
        if sample[1:] != last:
            kept.append([round(sample[0], 3), *sample[1:]])
        last = sample[1:]
    return kept


def curves(browser, runs):
    """Offsets at animation frames: scripted smooth scrolls and flings."""
    scripted, flung, nested = [], [], []
    for _ in range(runs):
        for distance in [10, 50, 100, 200, 400, 700, 1000, 2000, 5000]:
            scripted.append(scripted_curve(browser, 0, distance))
        scripted.append(scripted_curve(browser, 300, 700))
        browser.open(SMOOTH_PAGE, [], True)
        browser.evaluate("nodes.nested.style.scrollBehavior = 'smooth'; 0")
        for name in ["smooth", "nested"]:
            browser.evaluate(f"watch('{name}'); 0")
        browser.evaluate("act(['scrollIntoView', 'field', null]); 0")
        time.sleep(1.5)
        nested.append(browser.evaluate("window.watched"))
        browser.shut()
        for speed in FLING_SPEEDS:
            size = browser.open(SMOOTH_PAGE, [], True)
            browser.evaluate("nodes.smooth.style.height = '260px'; watch('smooth'); 0")
            browser.flick(120, 260, 0, -speed)
            time.sleep(3.0)
            samples = browser.evaluate("window.watched.smooth")
            flung.append({"speed": speed, "viewport": size, "samples": changes(samples)})
            browser.shut()
    return {"scripted": scripted, "flung": flung, "nested": [
        {name: changes(samples) for name, samples in run.items()} for run in nested]}



def fling_limits(browser):
    """The same fast swipe in a page and in a short inner scroller.

    CDP sets the layout viewport independently of the window size. A fixed
    inner scrollport and plenty of overflow separate the two possible caps
    from clamping at the content end. Keep only the settled readings.
    """
    results = []
    for height in (180, 457, 1500, 3000):
        for target in ('body', 'inner'):
            speeds = {
                1500: (3000, 4100, 4500, 4600, 5000, 6000),
                3000: (5000, 6000, 6500, 7000, 8000, 10000),
            }.get(height, (3000, 5000, 6000))
            for speed in speeds:
                page = [box('spacer', target, 0, 0, 300, 14000)]
                if target == 'inner':
                    page.insert(0, box('inner', 'body', 0, 0, 300, 160, HIDE + 'overflow:auto'))
                browser.open(page, [], True)
                try:
                    browser.call('Emulation.setDeviceMetricsOverride', {
                        'width': 800, 'height': height, 'deviceScaleFactor': 1, 'mobile': False,
                    })
                    browser.evaluate(FRAMES)
                    viewport, port = browser.evaluate(
                        f"[innerHeight, {'innerHeight' if target == 'body' else 'nodes.inner.clientHeight'}]"
                    )
                    assert viewport == height
                    read = 'scrollY' if target == 'body' else 'nodes.inner.scrollTop'
                    browser.flick(120, 140, 0, -speed)
                    time.sleep(2.4)
                    end = browser.evaluate(read)
                    assert 0 < end < 14000 - port
                    results.append({'target': target, 'viewport': viewport, 'scrollport': port,
                                    'speed': speed, 'end': end})
                finally:
                    browser.shut()
    return results

def touch_calibration(browser):
    """Boundary inputs for deciding when a touch pans, leaves a rail or flings."""
    cases = {}
    for side in (29.99, 30, 30.01):
        cases[f'rail_side_{side}'] = (TOUCH_PAGE, pan(140, 140, [(-side, -60), (-side - 3, -61)]))
    for ahead in (24.99, 25, 25.01):
        cases[f'rail_ratio_{ahead}'] = (TOUCH_PAGE, pan(140, 140, [(-20, -ahead), (-23, -ahead - 1)]))
    for side in (46.86, 46.874, 46.875, 46.876, 46.89):
        cases[f'rail_release_{side}'] = (TOUCH_PAGE, pan(140, 140, [(0, -40), (-side, -40), (-side - 3, -40)]))
    for hold in (79, 80, 81, 110):
        cases[f'fling_hold_{hold}'] = (SMOOTH_PAGE, [['style', 'smooth', 'height', '260px'],
            ['flick', 120, 260, 0, -2000, hold], ['wait', 1200]])
    out = []
    for name, (page, actions) in cases.items():
        _, taken = run(browser, page, actions, [], True)
        scroller = 'smooth' if name.startswith('fling') else 'inner'
        out.append({'name': name, 'scroller': scroller, 'actions': actions,
                    'end': taken[-1]['offsets'][scroller]})
    for age in (95, 99, 100, 101, 105):
        browser.open(SMOOTH_PAGE, [], True)
        try:
            browser.evaluate("nodes.smooth.style.height = '260px'; 0")
            moves = [(0, 260), (20, 230), (age - 90, 220)] + [(10, y) for y in range(200, 39, -20)]
            browser.clock = time.time() + 0.02
            for index, (delay, y) in enumerate(moves):
                time.sleep(max(0.0, browser.clock + delay / 1000 - time.time()))
                browser.touch('move' if index else 'start', 120, y, after=delay / 1000)
            time.sleep(max(0.0, browser.clock + 0.01 - time.time()))
            browser.touch('end', after=0.01)
            time.sleep(1.5)
            out.append({'name': f'speed_sample_age_{age}', 'moves': moves,
                        'end': browser.evaluate('nodes.smooth.scrollTop')})
        finally:
            browser.shut()
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--chrome", required=True)
    parser.add_argument("--group", action="append", choices=[*GROUPS, "curves"])
    extension = parser.add_mutually_exclusive_group()
    extension.add_argument("--extend-curves", action="store_true",
                           help="append fling endpoints without resampling the existing curves")
    extension.add_argument("--calibrate-touch", action="store_true",
                           help="append touch boundary cases without resampling the existing curves")
    parser.add_argument("--scenario", help="print one scenario instead of writing the group")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    digest = hashlib.sha256(Path(args.chrome).read_bytes()).hexdigest()
    args.output.mkdir(parents=True, exist_ok=True)
    head = {"chromium": VERSION, "platform": "linux", "input": "cdp", "chrome_sha256": digest}
    if args.extend_curves or args.calibrate_touch:
        field, capture = ("fling_limits", fling_limits) if args.extend_curves else (
            "touch_calibration", touch_calibration)
        path = args.output / "curves.json"
        original = path.read_text(encoding="utf-8")
        old = json.loads(original)
        if old["chrome_sha256"] != digest or field in old:
            raise SystemExit("expected original curves from the same Chrome binary")
        browser = Browser(args.chrome, 1)
        try:
            runs = [capture(browser) for _ in range(2)]
        finally:
            browser.close()
        # Like the existing curves, keep both runs: release can land on a
        # different animation frame, even when the CDP timestamps agree.
        with path.open("w", encoding="utf-8", newline="\n") as out:
            out.write(original.rstrip()[:-1].rstrip() + f',\n"{field}": '
                      + compact([result for run in runs for result in run]) + "\n}\n")
        print(path, path.stat().st_size)
        return
    for group in args.group or [*GROUPS, "curves"]:
        scales = [1] if group in ("curves", "removal", "hover", "smooth", "rails", "flings") else [1, 1.25]
        record = dict(head)
        if group == "curves":
            browser = Browser(args.chrome, 1)
            record.update(curves(browser, 2))
            browser.close()
            browser = Browser(args.chrome, 2)
            record["scripted_at_2"] = [scripted_curve(browser, 0, 400) for _ in range(2)]
            browser.close()
        else:
            page, scenarios, events, touch = GROUPS[group]
            record.update({"page": page, "events": events, "viewports": {}, "scales": {}})
            for scale in scales:
                browser = Browser(args.chrome, scale)
                product = browser.call("Browser.getVersion")["product"]
                if product != f"Chrome/{VERSION}":
                    raise SystemExit(f"expected Chrome/{VERSION}, found {product}")
                results, unstable = {}, []
                for name, steps in scenarios().items():
                    if args.scenario not in (None, name):
                        continue
                    size, first = run(browser, page, steps, events, touch)
                    _, second = run(browser, page, steps, events, touch)
                    if group == "flings":
                        first, second = settle_flings(first), settle_flings(second)
                    if group == "smooth":
                        first, second = settle_smooth(first), settle_smooth(second)
                    if first != second:
                        unstable.append(name)
                        print(name, json.dumps(first), json.dumps(second), sep="\n")
                    results[name] = first
                    record["viewports"][str(scale)] = size
                browser.close()
                if unstable:
                    raise SystemExit(f"{group} at {scale}: two runs differ: {unstable}")
                record["scales"][str(scale)] = results
        if args.scenario:
            print(json.dumps(record["scales"], indent=1))
            continue
        path = args.output / f"{group}.json"
        with path.open("w", encoding="utf-8", newline="\n") as out:
            out.write("{\n")
            lines = [f"{json.dumps(key)}: {compact(value)}" for key, value in record.items()]
            out.write(",\n".join(lines) + "\n}\n")
        print(path, path.stat().st_size)


def compact(value, depth=0):
    """JSON with one line per step."""
    if isinstance(value, dict) and depth < 3 and any(isinstance(v, (dict, list)) for v in value.values()):
        inner = ",\n".join(f"{json.dumps(k)}: {compact(v, depth + 1)}" for k, v in value.items())
        return "{\n" + inner + "\n}"
    if isinstance(value, list) and value and isinstance(value[0], (dict, list)):
        return "[\n" + ",\n".join(json.dumps(v) for v in value) + "\n]"
    return json.dumps(value)


if __name__ == "__main__":
    main()
