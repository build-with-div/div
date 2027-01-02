#!/usr/bin/env python3
"""Capture pinned Chromium 147 for popovers, invoker commands and the keyboard,
value and box behaviour of native form controls.

Each scenario builds a tree, runs steps against it and records, after every
step, the events the page saw since the last one (`type`, `target id`, and
`oldState>newState` for toggle events), the open popovers, the element with
the focus and each control's value. `call` steps also record what the call
returned or threw. `lists` changes the options of an open list. Two more parts
have no steps:

- `values`: what a control's `value` becomes after setting it, per type;
- `boxes`: border boxes of controls in Ahem, and for the date and time types
  the text and the box of each field in the control.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, then bring `lo` up. Each part
runs twice and must match.
"""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/native-popups-v1"
AHEM = ROOT / "crates/div-text/fonts/Ahem.ttf"

KEYS = {
    "Enter": ("Enter", 13, "\r"), " ": ("Space", 32, " "), "Escape": ("Escape", 27, None),
    "Tab": ("Tab", 9, None), "Backspace": ("Backspace", 8, None), "Delete": ("Delete", 46, None),
    "ArrowLeft": ("ArrowLeft", 37, None), "ArrowUp": ("ArrowUp", 38, None),
    "ArrowRight": ("ArrowRight", 39, None), "ArrowDown": ("ArrowDown", 40, None),
    "PageUp": ("PageUp", 33, None), "PageDown": ("PageDown", 34, None),
    "End": ("End", 35, None), "Home": ("Home", 36, None), "F4": ("F4", 115, None),
    "-": ("Minus", 189, "-"), ".": ("Period", 190, "."), "/": ("Slash", 191, "/"),
    ":": ("Semicolon", 186, ":"), "+": ("Equal", 187, "+"),
}
MODIFIERS = {"alt": 1, "ctrl": 2, "meta": 4, "shift": 8}


def at(x: int, y: int, w: int = 100, h: int = 20) -> str:
    return f"position: absolute; left: {x}px; top: {y}px; width: {w}px; height: {h}px; margin: 0"


def el(tag: str, id_: str, *children, **attributes) -> list:
    attributes = {k.rstrip("_").replace("_", "-"): v for k, v in attributes.items()}
    return [tag, {"id": id_, **attributes}, *children]


def pop(id_: str, x: int, y: int, *children, kind: str = "auto", **attributes) -> list:
    """A popover of 100x40 at a fixed place."""
    style = f"left: {x}px; top: {y}px; right: auto; bottom: auto; margin: 0; padding: 0; border: 0; width: 100px; height: 40px"
    return el("div", id_, *children, popover=kind, style=style, **attributes)


def button(id_: str, x: int, y: int, w: int = 60, **attributes) -> list:
    return el("button", id_, style=at(x, y, w), **attributes)


OUT = button("out", 600, 500)
P = pop("p", 10, 10)
Q = pop("q", 210, 10)


def scenario(tree: list, *steps, on=None) -> dict:
    return {"tree": tree, "steps": [list(step) for step in steps], "on": on or {}}


def call(id_, method, *args):
    return ("call", id_, method, *args)


POPOVERS = {
    "api_auto": scenario(
        [P, OUT], call("p", "showPopover"), call("p", "showPopover"), call("p", "hidePopover"),
        call("p", "hidePopover"), call("p", "togglePopover"), call("p", "togglePopover", True),
        call("p", "togglePopover", False), call("p", "togglePopover", False),
        call("p", "togglePopover", True), call("p", "togglePopover")),
    "coalesce": scenario([P], ("batch", ["p", "showPopover"], ["p", "hidePopover"], ["p", "showPopover"]),
                         ("batch", ["p", "hidePopover"], ["p", "showPopover"])),
    "errors": scenario(
        [el("div", "d"), pop("p", 10, 10, kind="nonsense"), el("dialog", "g", popover="auto"),
         pop("m", 10, 210, kind="manual")],
        call("d", "showPopover"), call("d", "hidePopover"), call("d", "togglePopover"),
        call("p", "showPopover"), call("m", "showPopover"), call("p", "hidePopover"), call("g", "showPopover"),
        call("g", "showModal"), call("g", "show"), call("g", "hidePopover"),
        call("g", "showModal"), call("g", "showPopover"), call("g", "close")),
    "replace_auto": scenario([P, Q], call("p", "showPopover"), call("q", "showPopover"),
                             call("p", "showPopover")),
    "manual": scenario(
        [pop("p", 10, 10, kind="manual"), pop("q", 210, 10, kind="manual"), pop("r", 410, 10), OUT],
        call("p", "showPopover"), call("q", "showPopover"), call("r", "showPopover"),
        ("click", "out"), ("key", "Escape"), call("p", "hidePopover")),
    "light_dismiss": scenario(
        [P, OUT], call("p", "showPopover"), ("click", "p"), ("press", "out"), ("release", "out"),
        call("p", "showPopover"), ("press", "p"), ("release", "out"),
        ("press", "out"), ("release", "p"), ("click", "out")),
    "light_dismiss_root": scenario([P], call("p", "showPopover"), ("click_at", 700, 550)),
    "nested_tree": scenario(
        [pop("p", 10, 10, pop("q", 210, 10), button("in", 0, 0)), OUT],
        call("p", "showPopover"), call("q", "showPopover"), ("click", "in"),
        call("q", "showPopover"), ("click", "q"), call("p", "hidePopover"),
        call("p", "showPopover"), call("q", "showPopover"), ("click", "out")),
    "nested_invoker": scenario(
        [pop("p", 10, 10, button("b", 0, 0, popovertarget="q")), Q, OUT],
        call("p", "showPopover"), ("click", "b"), ("click", "q"), ("key", "Escape"),
        ("click", "b"), ("click", "b"), ("click", "b"), ("click", "out")),
    "nested_source": scenario(
        [pop("p", 10, 10, button("b", 0, 0)), Q],
        call("p", "showPopover"), call("q", "showPopover", {"source": "b"}), ("key", "Escape"),
        ("key", "Escape")),
    "hint": scenario(
        [P, pop("h", 210, 10, kind="hint"), pop("i", 410, 10, kind="hint"), pop("q", 10, 210), OUT],
        call("p", "showPopover"), call("h", "showPopover"), call("i", "showPopover"),
        call("q", "showPopover"), call("h", "showPopover"), ("key", "Escape"), call("h", "showPopover"),
        ("click", "out")),
    "target_button": scenario(
        [button("t", 300, 300, popovertarget="p"),
         button("s", 400, 300, popovertarget="p", popovertargetaction="show"),
         button("h", 500, 300, popovertarget="p", popovertargetaction="hide"), P],
        ("click", "t"), ("click", "t"), ("click", "s"), ("click", "s"), ("click", "h"),
        ("click", "h"), ("focus", "t"), ("key", "Enter"), ("key", "Enter"), ("key", " ")),
    "target_input": scenario(
        [el("input", "t", type="button", popovertarget="p", style=at(300, 300)),
         el("input", "x", type="text", popovertarget="p", style=at(300, 340)),
         button("d", 300, 380, popovertarget="p", disabled=""),
         button("n", 300, 420, popovertarget="none"), P],
        ("click", "t"), ("click", "t"), ("click", "x"), ("click", "d"), ("click", "n")),
    "target_prevented": scenario(
        [button("t", 300, 300, popovertarget="p"), P], ("click", "t"),
        on={"click:t": "preventDefault"}),
    "target_in_form": scenario(
        [el("form", "f", button("t", 300, 300, popovertarget="p"),
            button("u", 400, 300, popovertarget="p", type="button")), P],
        ("click", "u"), ("click", "u")),
    "escape": scenario([P, Q, button("b", 300, 300)], ("focus", "b"), call("p", "showPopover"),
                       ("key", "Escape"), ("key", "Escape")),
    "escape_prevented": scenario([P, button("b", 300, 300)], ("focus", "b"), call("p", "showPopover"),
                                 ("key", "Escape"), on={"keydown:b": "preventDefault"}),
    "focus": scenario(
        [button("b", 300, 300, popovertarget="p"),
         pop("p", 10, 10, el("input", "x", style=at(0, 0)), el("input", "y", autofocus="", style=at(0, 20))),
         pop("q", 210, 10, el("input", "z", style=at(0, 0))), pop("r", 410, 10, autofocus="", tabindex="0")],
        ("click", "b"), ("click", "b"), ("focus", "b"), call("q", "showPopover"), ("focus", "z"),
        call("q", "hidePopover"), call("r", "showPopover"), call("r", "hidePopover"),
        ("click", "b"), ("click_at", 700, 550)),
    "tab_order": scenario(
        [button("a", 300, 300, popovertarget="p"), button("b", 300, 340),
         pop("p", 10, 10, el("input", "x", style=at(0, 0)), el("input", "y", style=at(0, 20)))],
        ("click", "a"), ("key", "Tab"), ("key", "Tab"), ("key", "Tab"), ("key", "Tab", ["shift"]),
        ("key", "Tab", ["shift"]), ("key", "Tab", ["shift"])),
    "beforetoggle_prevented": scenario(
        [P], call("p", "showPopover"), call("p", "togglePopover"), on={"beforetoggle:p": "preventDefault"}),
    "attribute_changes": scenario(
        [P, Q], call("p", "showPopover"), ("attr", "p", "popover", "manual"), call("p", "showPopover"),
        ("attr", "p", "popover", "manual"), ("attr", "p", "popover", None), ("attr", "p", "popover", ""),
        call("p", "showPopover"), ("remove", "p")),
    "modal_closes": scenario([P, el("dialog", "g", button("x", 0, 0)), pop("m", 210, 10, kind="manual")],
                             call("p", "showPopover"), call("m", "showPopover"), call("g", "showModal"),
                             call("p", "showPopover"), ("key", "Escape"), ("key", "Escape")),
    "in_modal": scenario([el("dialog", "g", pop("p", 210, 10), button("x", 0, 0))],
                         call("g", "showModal"), call("p", "showPopover"), ("key", "Escape"),
                         call("p", "showPopover"), call("g", "close")),
    "commands": scenario(
        [button("s", 300, 300, commandfor="p", command="show-popover"),
         button("t", 300, 340, commandfor="p", command="toggle-popover"),
         button("h", 300, 380, commandfor="p", command="hide-popover"),
         button("c", 300, 420, commandfor="p", command="--custom"),
         button("n", 300, 460, commandfor="p", command="nonsense"), P],
        ("click", "s"), ("click", "s"), ("click", "h"), ("click", "h"), ("click", "t"), ("click", "t"),
        ("click", "c"), ("click", "n")),
    "dialog_commands": scenario(
        [button("m", 300, 300, commandfor="g", command="show-modal"),
         el("dialog", "g", button("c", 0, 0, commandfor="g", command="close", value="yes"),
            button("r", 0, 40, commandfor="g", command="request-close", value="maybe"),
            style="left: 10px; top: 10px; margin: 0; padding: 0; border: 0; width: 200px; height: 100px")],
        ("click", "m"), ("click", "c"), ("click", "m"), ("click", "r")),
    "command_prevented": scenario(
        [button("s", 300, 300, commandfor="p", command="show-popover"), P], ("click", "s"),
        on={"command:p": "preventDefault"}),
}

OPTIONS = [el("option", "o1", "Apple", value="a"), el("option", "o2", "Banana", value="b"),
           el("option", "o3", "Blueberry", value="c", disabled=""), el("option", "o4", "Cherry", value="d"),
           el("option", "o5", "Citrus")]


def select(*children, **attributes) -> list:
    return el("select", "s", *(children or OPTIONS), style=at(10, 10), **attributes)


GROUPED = [el("optgroup", "g1", el("option", "o1", "Red", value="r"), label="Warm"),
           el("optgroup", "g2", el("option", "o2", "Blue", value="b"), label="Cold", disabled=""),
           el("optgroup", "g3", el("option", "o3", "Gray", value="g"), label="None")]
LIST = [el("option", f"o{i}", f"Item {i}", value=str(i), style="height: 20px") for i in range(1, 7)]


def listbox(**attributes) -> list:
    return el("select", "s", *LIST, style=at(10, 10, 100, 120) + "; padding: 0; border: 0", **attributes)


def field(kind: str, w: int = 200, **attributes) -> list:
    return el("input", "i", type=kind, style=at(10, 10, w), **attributes)


def keys(*names):
    return [("key", name) if isinstance(name, str) else ("key", *name) for name in names]


RANGE_KEYS = keys("ArrowRight", "ArrowUp", "ArrowLeft", "ArrowDown", "PageUp", "PageDown", "End", "Home")

CONTROLS = {
    "select_closed_keys": scenario([select()], ("focus", "s"), *keys(
        "ArrowDown", "ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp", "Home", "End", "PageUp", "PageDown",
        "ArrowLeft", "ArrowRight")),
    "select_closed_typeahead": scenario([select()], ("focus", "s"), *keys("b"), ("wait", 1200),
                                        *keys("c"), ("wait", 1200), *keys("c"), ("wait", 1200),
                                        *keys("c", "i"), ("wait", 1200), *keys("x")),
    "select_open_enter": scenario([select()], ("focus", "s"), *keys(
        " ", "ArrowDown", "ArrowDown", "Enter")),
    "select_open_escape": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown", "Escape")),
    "select_open_tab": scenario([select(), button("b", 300, 10)], ("focus", "s"), *keys(
        " ", "ArrowDown", "Tab")),
    "select_open_alt": scenario([select()], ("focus", "s"), *keys(
        ("ArrowDown", ["alt"]), "ArrowDown", ("ArrowUp", ["alt"]), "F4", "End", "Enter")),
    "select_open_typeahead": scenario([select()], ("focus", "s"), *keys(" ", "c", "Enter")),
    "select_enter_closed": scenario([select()], ("focus", "s"), *keys("Enter", "Escape")),
    "select_mouse": scenario([select(), OUT], ("press", "s"), ("release", "s"), ("key", "ArrowDown"),
                             ("key", "Enter"), ("click", "s"), ("key", "Escape")),
    "select_prevented": scenario([select()], ("press", "s"), ("release", "s"), ("key", "ArrowDown"),
                                 on={"mousedown:s": "preventDefault"}),
    "select_groups": scenario([select(*GROUPED)], ("focus", "s"), *keys("ArrowDown", "ArrowDown", "ArrowUp")),
    "select_initial": scenario(
        [select(el("option", "o0", "None", value="", disabled=""), el("option", "o1", "One")),
         el("select", "t", el("option", "u0", "x", selected=""), el("option", "u1", "y", selected=""),
            style=at(10, 40)),
         el("select", "u", style=at(10, 70)), el("select", "v", el("option", "v1", "  a   b  "),
                                                  size="3", style=at(10, 100, 100, 60))], ("read",)),
    "select_api": scenario([select()], ("set", "s", "value", "d"), ("set", "s", "value", "nope"),
                           ("set", "s", "selectedIndex", 1), ("set", "s", "selectedIndex", -1),
                           ("set", "o4", "selected", True), ("set", "s", "value", "Citrus")),
    "select_disabled": scenario([select(disabled="")], ("click", "s"), ("key", "ArrowDown")),
    "listbox_mouse": scenario([listbox(size="6")], ("click", "o2"), ("click", "o4"), ("click", "o4"),
                              ("press", "o1"), ("move", "o3"), ("release", "o3")),
    "listbox_keys": scenario([listbox(size="6")], ("focus", "s"), *keys(
        "ArrowDown", "ArrowDown", "End", "ArrowUp", "Home", "PageDown", " ")),
    "multiple_mouse": scenario([listbox(multiple="")], ("click", "o2"), ("click", "o4"),
                               ("click", "o2", ["ctrl"]), ("click", "o6", ["shift"]),
                               ("click", "o6", ["ctrl"]), ("press", "o1"), ("move", "o3"), ("release", "o3")),
    "multiple_keys": scenario([listbox(multiple="")], ("focus", "s"), *keys(
        "ArrowDown", "ArrowDown", ("ArrowDown", ["shift"]), ("ArrowDown", ["shift"]),
        ("ArrowUp", ["shift"]), ("ArrowDown", ["ctrl"]), (" ", ["ctrl"]), ("a", ["ctrl"]), "Home", ("End", ["shift"]))),
    "number_keys": scenario([field("number", min="0", max="10", step="3")], ("focus", "i"), *keys(
        "ArrowUp", "ArrowUp", "ArrowDown", "PageUp", "ArrowUp", "ArrowUp", "Enter"), ("blur", "i")),
    "number_typing": scenario([field("number")], ("focus", "i"), *keys(
        "a", "1", "2", ".", "5", "e", "x", "-", "3"), ("blur", "i"), ("focus", "i"),
        ("select", "i"), *keys("-", "4", "ArrowUp", "Backspace"), ("blur", "i")),
    "number_unaligned": scenario([field("number", value="5", min="1", step="3")], ("focus", "i"),
                                 *keys("ArrowUp", "ArrowDown", "ArrowDown", "ArrowDown")),
    "number_any": scenario([field("number", value="1.5", step="any")], ("focus", "i"), *keys("ArrowUp"),
                           call("i", "stepUp")),
    "number_step_api": scenario(
        [field("number", value="1", min="0", max="9", step="2")], call("i", "stepUp"), call("i", "stepUp", 2),
        call("i", "stepUp", 9), call("i", "stepDown", 3), call("i", "stepDown", 99),
        ("set", "i", "value", ""), call("i", "stepUp"), ("set", "i", "valueAsNumber", 7.5), call("i", "stepUp")),
    "number_spin": scenario([field("number", 100, value="3")], ("press_at", 100, 14), ("release_at", 100, 14),
                            ("press_at", 100, 26), ("release_at", 100, 26), ("blur", "i")),
    "number_readonly": scenario([field("number", value="3", readonly="")], ("focus", "i"), *keys("ArrowUp"),
                                call("i", "stepUp")),
    "range_keys": scenario([field("range")], ("focus", "i"), *RANGE_KEYS),
    "range_steps": scenario([field("range", min="-1", max="1", step="0.1", value="0")], ("focus", "i"), *RANGE_KEYS),
    "range_any": scenario([field("range", min="0", max="1", step="any", value="0.5")], ("focus", "i"), *RANGE_KEYS),
    "range_coarse": scenario([field("range", min="1", max="10", step="4")], ("focus", "i"), *RANGE_KEYS),
    "range_rtl": scenario([field("range", dir="rtl")], ("focus", "i"), *RANGE_KEYS),
    "range_drag": scenario([field("range", 116, min="0", max="10")], ("press_at", 38, 20),
                           ("move_at", 78, 20), ("move_at", 79, 20), ("move_at", 400, 20), ("release_at", 400, 20)),
    "range_click": scenario([field("range", 116, min="0", max="10")], ("press_at", 38, 20), ("release_at", 38, 20),
                            ("press_at", 78, 20), ("move_at", 98, 20), ("release_at", 98, 20)),
    "number_spin_shown": scenario([field("number", 100, value="3")], ("move_at", 100, 20), ("wait", 100),
                                  ("press_at", 100, 26), ("release_at", 100, 26), ("press_at", 100, 15),
                                  ("release_at", 100, 15), ("press_at", 100, 15), ("release_at", 100, 15)),
    "number_spin_up": scenario([field("number", 100, value="3")], ("press_at", 100, 17), ("release_at", 100, 17),
                               ("press_at", 100, 17), ("release_at", 100, 17), ("press_at", 100, 14),
                               ("release_at", 100, 14)),
    "date_typing": scenario([field("date")], ("focus", "i"), *keys("1", "2", "2", "4", "2", "0", "2", "6"),
                            ("blur", "i")),
    "date_typing_short": scenario([field("date")], ("focus", "i"), *keys("3", "9", "1", "9", "9", "9", "ArrowLeft",
                                                                       "Backspace", "7")),
    "date_arrows": scenario([field("date", value="2026-01-31")], ("focus", "i"), *keys(
        "ArrowUp", "ArrowDown", "ArrowRight", "ArrowUp", "ArrowDown", "ArrowRight", "ArrowUp", "ArrowRight", "ArrowLeft",
        "Delete"), ("blur", "i")),
    "date_arrows_empty": scenario([field("date", min="2020-03-05", max="2022-10-11")], ("focus", "i"), *keys(
        "ArrowUp", "ArrowUp", "Tab", "ArrowDown", "Tab", "ArrowUp"), call("i", "stepUp")),
    "date_step_api": scenario([field("date", value="2024-02-28", step="2")], call("i", "stepUp"),
                              call("i", "stepDown", 2), ("read_number", "i"), ("set", "i", "valueAsNumber", 0)),
    "date_separator": scenario([field("date")], ("focus", "i"), *keys("1", "/", "5", "/", "1", "9")),
    "date_february": scenario([field("date")], ("focus", "i"), *keys("0", "2", "3", "0", "2", "0", "2", "6"),
                              ("blur", "i")),
    "date_open": scenario([field("date", value="2026-01-15")], ("focus", "i"), *keys(
        ("ArrowDown", ["alt"]), "ArrowRight", "ArrowDown", "Enter")),
    "date_open_escape": scenario([field("date", value="2026-01-15")], ("focus", "i"), *keys(
        ("ArrowDown", ["alt"]), "ArrowRight", "Escape")),
    "time_typing": scenario([field("time")], ("focus", "i"), *keys("9", "3", "0", "p"), ("blur", "i")),
    "time_arrows": scenario([field("time", value="11:59")], ("focus", "i"), *keys(
        "ArrowUp", "ArrowDown", "ArrowRight", "ArrowUp", "ArrowRight", "ArrowDown", "Backspace")),
    "time_seconds": scenario([field("time", value="11:59:07", step="1")], ("focus", "i"), *keys(
        "ArrowRight", "ArrowRight", "ArrowUp"), call("i", "stepUp", 60)),
    "month_typing": scenario([field("month")], ("focus", "i"), *keys("j", "ArrowDown", "ArrowRight", "2", "0", "2", "6")),
    "week_typing": scenario([field("week")], ("focus", "i"), *keys("5", "3", "2", "0", "2", "6")),
    "datetime_typing": scenario([field("datetime-local")], ("focus", "i"), *keys(
        "1", "2", "2", "4", "2", "0", "2", "6", "Tab", "9", "3", "0", "a")),
    "color_keys": scenario([field("color", value="#ff0000")], ("focus", "i"), ("set", "i", "value", "#00FF7f"),
                           ("attr", "i", "value", "#123456")),
}

KEY_EVENTS = ["keydown", "keypress", "keyup"]
PRESS_EVENTS = ["pointerdown", "mousedown", "pointerup", "mouseup", "focusin", "focusout"]
WHEN = {"date": "2026-01-15", "month": "2026-01", "week": "2026-W03", "datetime-local": "2026-01-15T11:59", "time": "11:59"}


def opened(kind: str, *names, **attributes) -> dict:
    """The keys `names` in the open picker of a field that has a value."""
    return scenario([field(kind, value=WHEN[kind], **attributes)], ("focus", "i"),
                    *keys(("ArrowDown", ["alt"]), *names))


# What happens around an open picker or list: which events the page sees, what
# closes it, and what its keys do.
PICKERS = {
    "select_keys_seen": {**scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown", "c", "Enter", "a")),
                         "trace": KEY_EVENTS},
    "select_press_outside": {**scenario([select(), OUT], ("press", "s"), ("release", "s"), ("press", "out"), ("release", "out"),
                                        ("click", "out")), "trace": PRESS_EVENTS},
    "select_press_again": {**scenario([select()], ("press", "s"), ("release", "s"), ("press", "s"), ("release", "s"),
                                      ("click", "s")), "trace": PRESS_EVENTS},
    "select_click_option": {**scenario([select()], ("click", "s"), ("move_at", 40, 60), ("press_at", 40, 60), ("release_at", 40, 60)),
                            "trace": PRESS_EVENTS},
    "select_blur": scenario([select(), OUT], ("focus", "s"), *keys(" ", "ArrowDown"), ("blur", "s")),
    "select_focus_other": scenario([select(), OUT], ("focus", "s"), *keys(" ", "ArrowDown"), ("focus", "out")),
    "select_removed": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown"), ("remove", "s")),
    "select_hidden": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown"), ("attr", "s", "style", "display: none")),
    "select_disabled_open": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown"), ("attr", "s", "disabled", "")),
    "select_value_set_open": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown"), ("set", "s", "value", "d"), *keys("Enter")),
    "select_option_removed_open": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown"), ("remove", "o1"), *keys("Enter")),
    "select_open_keys": scenario([select()], ("focus", "s"), *keys(
        " ", "End", "ArrowDown", "Home", "ArrowUp", "PageDown", "PageUp", "ArrowRight", "ArrowLeft", "Enter")),
    "select_open_space": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown", " ", "Enter")),
    "select_open_empty": scenario([el("select", "s", style=at(10, 10))], ("focus", "s"), *keys(" ", "Enter"), ("click", "s")),
    "select_keydown_prevented": scenario([select()], ("focus", "s"), *keys(" ", "ArrowDown", "Enter"),
                                         on={"keydown:s": "preventDefault"}),
    "select_keypress_prevented": scenario([select()], ("focus", "s"), *keys(" ", "Enter", "b"),
                                          on={"keypress:s": "preventDefault"}),
    "select_right_press": scenario([select()], ("right_press", "s"), ("right_release", "s")),
    "select_wheel": scenario([select(), el("div", "tall", style="height: 3000px")], ("click", "s"), ("wheel_at", 300, 300, 40), ("key", "Enter")),
    "select_show_picker": scenario([select(), OUT], call("s", "showPicker"), ("click", "out"), call("s", "showPicker"), ("key", "ArrowDown"),
                                   ("key", "Enter"), ("click", "out"), ("wait", 5500), call("s", "showPicker")),
    "show_picker_errors": scenario(
        [select(disabled=""), field("text"), el("input", "r", type="date", readonly="", style=at(10, 50, 200)),
         el("input", "n", type="number", style=at(10, 90, 200)), el("input", "k", type="checkbox", style=at(10, 130, 20)), OUT],
        ("click", "out"), call("s", "showPicker"), call("i", "showPicker"), call("r", "showPicker"), call("n", "showPicker"),
        call("k", "showPicker")),
    "date_keys_seen": {**opened("date", "ArrowRight", "1", "Enter", "1"), "trace": KEY_EVENTS},
    "date_open_f4": scenario([field("date", value="2026-01-15")], ("focus", "i"), *keys("F4", "ArrowLeft", "Enter")),
    "date_open_space": scenario([field("date", value="2026-01-15")], ("focus", "i"), *keys(" ", "ArrowLeft", " ")),
    "date_open_enter": scenario([field("date", value="2026-01-15")], ("focus", "i"), *keys("Enter", "Escape")),
    "date_open_moves": opened("date", "Home", "End", "PageDown", "PageUp", ("PageDown", ["shift"]), "ArrowUp", "ArrowLeft", "t", "m", "Enter"),
    "date_open_step": opened("date", "ArrowRight", "ArrowDown", "ArrowLeft", "Enter", step="3", min="2026-01-05", max="2026-02-01"),
    "date_open_limits": opened("date", "PageDown", "PageDown", "PageUp", "PageUp", "Enter", min="2026-01-05", max="2026-02-01"),
    "date_open_empty_limits": scenario([field("date", min="2020-03-05", max="2022-10-11")], ("focus", "i"), *keys(
        ("ArrowDown", ["alt"]), "ArrowLeft", "Enter")),
    "date_open_escape_twice": opened("date", "ArrowRight", "Escape", "Escape"),
    "date_open_escape_clean": opened("date", "Escape", "Escape"),
    "date_open_blur": scenario([field("date", value="2026-01-15")], ("focus", "i"), *keys(
        ("ArrowDown", ["alt"]), "ArrowRight"), ("blur", "i")),
    "date_open_tab": opened("date", "ArrowRight", "Tab", "Tab", "Tab", "Tab"),
    "date_open_mouse": scenario([field("date", value="2026-01-15")], ("press_at", 196, 20), ("release_at", 196, 20), *keys("ArrowRight"),
                                ("press_at", 400, 400), ("release_at", 400, 400)),
    "date_open_mouse_again": scenario([field("date", value="2026-01-15")], ("press_at", 196, 20), ("release_at", 196, 20),
                                      ("press_at", 196, 20), ("release_at", 196, 20), ("press_at", 196, 20), ("release_at", 196, 20)),
    "date_text_press": scenario([field("date", value="2026-01-15")], ("press_at", 20, 20), ("release_at", 20, 20)),
    "date_readonly_open": scenario([field("date", value="2026-01-15", readonly="")], ("press_at", 196, 20), ("release_at", 196, 20),
                                   *keys(("ArrowDown", ["alt"]))),
    "month_open": opened("month", "ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp", "PageDown", "PageUp", "End", "Home", "Enter"),
    "week_open": opened("week", "ArrowDown", "ArrowUp", "ArrowRight", "ArrowLeft", "PageDown", "PageUp", "Enter"),
    "time_open": opened("time", "ArrowDown", "ArrowDown", "ArrowUp", "ArrowRight", "ArrowDown", "ArrowRight", "ArrowDown", "ArrowLeft", "End",
                        "Home", "PageDown", "PageUp", "Enter"),
    "time_open_escape": opened("time", "ArrowDown", "Escape", "Escape"),
    "time_open_empty": scenario([field("time")], ("focus", "i"), *keys(("ArrowDown", ["alt"]), "Escape")),
    "time_open_seconds": opened("time", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowDown", "ArrowLeft", "ArrowDown", "Enter", step="1"),
    "time_open_step": opened("time", "ArrowDown", "ArrowRight", "ArrowDown", "Enter", step="900"),
    "datetime_open": opened("datetime-local", "ArrowRight", "ArrowDown", "Tab", "Tab", "Tab", "ArrowDown", "Enter"),
    "color_open": scenario([field("color", value="#ff0000")], ("focus", "i"), *keys(" ", "ArrowLeft", "ArrowDown", "Enter")),
    "color_open_escape": scenario([field("color", value="#ff0000")], ("focus", "i"), *keys("Enter", "ArrowLeft", "ArrowDown", "Escape")),
    "color_open_tabs": scenario([field("color", value="#336699")], ("focus", "i"), *keys(" ", "Tab", "ArrowRight", "Tab", "Tab", "ArrowUp", "Enter")),
    **{f"color_open_moves_{tabs}": scenario([field("color", value="#336699")], ("focus", "i"), *keys(
        " ", *["Tab"] * tabs, "ArrowLeft", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowUp", "ArrowDown", "Home", "End", "Enter"))
       for tabs in range(5)},
    "date_open_step_left": opened("date", "ArrowLeft", "ArrowUp", "Enter", step="3", min="2026-01-05", max="2026-02-01"),
    "date_open_clear": opened("date", "Tab", "Enter"),
    "date_open_today": opened("date", "Tab", "Tab", "Enter", max="2026-01-20"),
    "color_open_mouse": scenario([field("color", value="#336699"), OUT], ("click", "i"), ("key", "ArrowLeft"), ("press", "out"), ("release", "out")),
}

# What an open list does when its options change under it. The list hears of a
# change after the page does, so each change has time to arrive.
SOON = ("wait", 300)
AVOCADO = el("option", "o0", "Avocado", value="v")
FRUIT = el("optgroup", "g", el("option", "n1", "Fig", value="f"), el("option", "n2", "Grape", value="g"), label="More")
REBUILT = [el("option", f"{option[1]['id']}n", *option[2:], **{k: v for k, v in option[1].items() if k != "id"}) for option in OPTIONS]


def changed(before: list, change: tuple, *after, tree=None) -> dict:
    """An open list with the keys `before`, a change and then the keys `after`."""
    changes = change if isinstance(change, list) else [change]
    return scenario([select(*(tree or [])), OUT], ("focus", "s"), *keys(" ", *before),
                    *(step for one in changes for step in (one, SOON)), *keys(*after))


def together(*steps) -> tuple:
    return ("together", *(list(step) for step in steps))


FIRST = ("insert", "s", "o1", AVOCADO)
LAST = ("insert", "s", None, AVOCADO)
NONE = together(*(("remove", option[1]["id"]) for option in OPTIONS))
AGAIN = together(*(("remove", option[1]["id"]) for option in OPTIONS), *(("insert", "s", None, option) for option in REBUILT))
MANY = [el("option", f"m{i}", f"Item {i}", value=f"m{i}") for i in range(40)]
LISTS = {
    "added_before": changed(["ArrowDown"], FIRST, "Enter"),
    "added_before_down": changed(["ArrowDown"], FIRST, "ArrowDown", "Enter"),
    "added_before_up": changed(["ArrowDown"], FIRST, "ArrowUp", "Enter"),
    "added_before_escape": changed(["ArrowDown"], FIRST, "Escape"),
    "added_before_tab": changed(["ArrowDown"], FIRST, "Tab"),
    "added_before_no_key": changed([], FIRST, "Enter"),
    "added_before_no_key_down": changed([], FIRST, "ArrowDown", "Enter"),
    "added_before_no_key_escape": changed([], FIRST, "Escape"),
    "added_before_twice": changed(["ArrowDown"], [FIRST, ("insert", "s", "o0", el("option", "o9", "Almond", value="m"))], "Enter"),
    "added_before_at_once": scenario([select(), OUT], ("focus", "s"), *keys(" ", "ArrowDown"), FIRST, *keys("Enter")),
    "added_before_blur": scenario([select(), OUT], ("focus", "s"), *keys(" ", "ArrowDown"), FIRST, SOON, ("focus", "out")),
    "added_after": changed(["ArrowDown"], LAST, "End", "Enter"),
    "added_after_letter": changed(["ArrowDown"], LAST, "a", "v", "Enter"),
    "added_group": changed(["ArrowDown"], ("insert", "s", "o1", FRUIT), "Enter"),
    "added_group_no_key": changed([], ("insert", "s", "o1", FRUIT), "Enter"),
    "added_group_down": changed(["ArrowDown"], ("insert", "s", "o1", FRUIT), "ArrowDown", "Enter"),
    "added_line": changed(["ArrowDown"], ("insert", "s", "o2", el("hr", "h")), "Enter"),
    "added_line_down": changed(["ArrowDown"], ("insert", "s", "o2", el("hr", "h")), "ArrowDown", "Enter"),
    "removed_before": changed(["ArrowDown"], ("remove", "o1"), "Enter"),
    "removed_before_down": changed(["ArrowDown"], ("remove", "o1"), "ArrowDown", "Enter"),
    "removed_before_up": changed(["ArrowDown"], ("remove", "o1"), "ArrowUp", "Enter"),
    "removed_before_escape": changed(["ArrowDown"], ("remove", "o1"), "Escape"),
    "removed_marked": changed(["End"], ("remove", "o4"), "Enter"),
    "removed_chosen": changed([], ("remove", "o1"), "Enter"),
    "removed_last": changed(["End"], ("remove", "o5"), "Enter"),
    "removed_last_down": changed(["End"], ("remove", "o5"), "ArrowDown", "Enter"),
    "removed_last_up": changed(["End"], ("remove", "o5"), "ArrowUp", "Enter"),
    "removed_last_escape": changed(["End"], ("remove", "o5"), "Escape"),
    "removed_last_back": changed(["End"], [("remove", "o5"), LAST], "Enter"),
    "removed_all": changed(["ArrowDown"], NONE, "Enter"),
    "removed_all_escape": changed(["ArrowDown"], NONE, "Escape"),
    "removed_all_filled": changed(["ArrowDown"], [NONE, together(("insert", "s", None, AVOCADO), ("insert", "s", None, FRUIT))], "Enter"),
    "removed_all_filled_down": changed(["ArrowDown"], [NONE, together(("insert", "s", None, AVOCADO), ("insert", "s", None, FRUIT))],
                                       "ArrowDown", "Enter"),
    "rebuilt": changed(["End"], AGAIN, "Enter"),
    "rebuilt_escape": changed(["End"], AGAIN, "Escape"),
    "rebuilt_no_key": changed([], AGAIN, "Escape"),
    "reordered": changed(["ArrowDown"], ("insert", "s", None, "o1"), "Enter"),
    "reordered_marked": changed(["ArrowDown"], ("insert", "s", None, "o2"), "ArrowDown", "Enter"),
    "text": changed([], ("text", "o4", "Damson"), "d", "Enter"),
    "text_old": changed([], ("text", "o4", "Damson"), "c", "Enter"),
    "text_marked": changed(["ArrowDown"], ("text", "o2", "Damson"), "Enter"),
    "label": changed([], ("attr", "o4", "label", "Damson"), "d", "Enter"),
    "value": changed(["ArrowDown"], ("attr", "o2", "value", "z"), "Enter"),
    "letters_go_on": changed(["c"], LAST, "i", "Enter"),
    "disabled_marked": changed(["ArrowDown"], ("attr", "o2", "disabled", ""), "Enter"),
    "disabled_marked_escape": changed(["ArrowDown"], ("attr", "o2", "disabled", ""), "Escape"),
    "disabled_marked_down": changed(["ArrowDown"], ("attr", "o2", "disabled", ""), "ArrowDown", "Enter"),
    "disabled_marked_up": changed(["ArrowDown"], ("attr", "o2", "disabled", ""), "ArrowUp", "Enter"),
    "disabled_next": changed([], ("attr", "o2", "disabled", ""), "ArrowDown", "Enter"),
    "enabled_next": changed(["ArrowDown"], ("attr", "o3", "disabled", None), "ArrowDown", "Enter"),
    "group_disabled": changed([], ("attr", "g1", "disabled", ""), "Enter", tree=GROUPED),
    "group_disabled_down": changed([], ("attr", "g1", "disabled", ""), "ArrowDown", "Enter", tree=GROUPED),
    "group_enabled_down": changed([], ("attr", "g2", "disabled", None), "ArrowDown", "Enter", tree=GROUPED),
    "group_removed": changed(["ArrowDown"], ("remove", "g1"), "Enter", tree=GROUPED),
    "group_label": changed(["ArrowDown"], ("attr", "g1", "label", "Hot"), "Enter", tree=GROUPED),
    "not_shown": changed(["ArrowDown"], ("attr", "o2", "style", "display: none"), "Enter"),
    "not_shown_down": changed([], ("attr", "o2", "style", "display: none"), "ArrowDown", "Enter"),
    "not_shown_escape": changed(["ArrowDown"], ("attr", "o2", "style", "display: none"), "Escape"),
    "not_shown_marked_down": changed(["ArrowDown"], ("attr", "o2", "style", "display: none"), "ArrowDown", "Enter"),
    "not_shown_marked_up": changed(["End"], ("attr", "o5", "style", "display: none"), "ArrowUp", "Enter"),
    "not_shown_marked_letter": changed(["ArrowDown"], ("attr", "o2", "style", "display: none"), "c", "Enter"),
    "not_shown_before": changed(["ArrowDown"], ("attr", "o1", "style", "display: none"), "Enter"),
    "not_shown_group": changed(["ArrowDown"], ("attr", "g1", "style", "display: none"), "Enter", tree=GROUPED),
    "not_shown_group_up": changed(["ArrowDown"], ("attr", "g1", "style", "display: none"), "ArrowUp", "Enter", tree=GROUPED),
    "shown_again": changed(["ArrowDown"], [("attr", "o2", "style", "display: none"), ("attr", "o2", "style", None)], "ArrowDown", "Enter"),
    "lost_to_label_escape": changed(["ArrowDown"], ("insert", "s", "o2", FRUIT), "Escape"),
    "lost_to_label_down": changed(["ArrowDown"], ("insert", "s", "o2", FRUIT), "ArrowDown", "Enter"),
    "lost_to_line_escape": changed(["ArrowDown"], ("insert", "s", "o2", el("hr", "h")), "Escape"),
    "lost_blur": scenario([select(), OUT], ("focus", "s"), *keys(" ", "End"), ("remove", "o5"), SOON, ("focus", "out")),
    "lost_key_escape": changed(["End"], ("remove", "o5"), "ArrowDown", "Escape"),
    "lost_letter": changed(["End"], ("remove", "o5"), "b", "Enter"),
    "lost_back_escape": changed(["End"], [("remove", "o5"), LAST], "Escape"),
    "lost_filled_escape": changed(["ArrowDown"], [NONE, together(("insert", "s", None, AVOCADO), ("insert", "s", None, FRUIT))], "Escape"),
    "lost_chosen_later": changed(["End"], together(("set", "s", "value", "d"), ("remove", "o5")), "Enter"),
    "lost_chosen_before": scenario([select()], ("set", "s", "value", "b"), ("focus", "s"), *keys(" ", "End"), ("remove", "o5"), SOON,
                                   *keys("ArrowDown", "Enter")),
    "lost_nothing_chosen": changed(["End"], together(("remove", "o5"), ("set", "s", "selectedIndex", -1)), "Enter"),
    "lost_nothing_chosen_down": changed(["End"], together(("remove", "o5"), ("set", "s", "selectedIndex", -1)), "ArrowDown", "Enter"),
    "lost_nothing_chosen_up": changed(["End"], together(("remove", "o5"), ("set", "s", "selectedIndex", -1)), "ArrowUp", "Enter"),
    "lost_no_key_down": changed([], ("insert", "s", "o1", FRUIT), "ArrowDown", "Enter"),
    "lost_no_key_up": changed([], ("insert", "s", "o1", FRUIT), "ArrowUp", "Enter"),
    "lost_no_key_removed_down": scenario([select()], ("set", "s", "value", "d"), ("focus", "s"), *keys(" "),
                                         together(("remove", "o4"), ("remove", "o5")), SOON, *keys("ArrowDown", "Enter")),
    "lost_no_key_filled_down": changed([], [NONE, together(("insert", "s", None, AVOCADO), ("insert", "s", None, FRUIT))],
                                       "ArrowDown", "Enter"),
    "lost_then_added": changed(["End"], [("remove", "o5"), FIRST], "Enter"),
    "lost_then_added_down": changed(["End"], [("remove", "o5"), FIRST], "ArrowDown", "Enter"),
    "lost_then_chosen": changed(["End"], [("remove", "o5"), ("set", "s", "value", "d")], "Enter"),
    "lost_then_chosen_up": changed(["End"], [("remove", "o5"), ("set", "s", "value", "d")], "ArrowUp", "Enter"),
    "lost_two_keys_down": changed(["ArrowDown", "End"], ("remove", "o5"), "ArrowDown", "Enter"),
    "lost_twice_down": scenario([select()], ("focus", "s"), *keys(" ", "End"), ("remove", "o5"), SOON, *keys("End"), ("remove", "o4"),
                                SOON, *keys("ArrowDown", "Enter")),
    "lost_and_chosen_down": changed(["End"], together(("set", "s", "value", "d"), ("remove", "o5")), "ArrowDown", "Enter"),
    "lost_home": changed(["End"], together(("set", "s", "value", "d"), ("remove", "o5")), "Home", "Enter"),
    "lost_letter_next": changed(["End"], ("remove", "m39"), "i", "Enter", tree=MANY),
    "lost_page_down": changed([], ("insert", "s", "m0", el("hr", "h")), "PageDown", "Enter", tree=MANY),
    "lost_page_up": changed([], ("insert", "s", "m0", el("hr", "h")), "PageUp", "Enter", tree=MANY),
    "kept_place_escape": changed(["ArrowUp"], FIRST, "Escape"),
    "empty_filled_up": scenario([el("select", "s", style=at(10, 10))], ("focus", "s"), *keys(" "),
                                together(*(("insert", "s", None, option) for option in OPTIONS)), SOON, *keys("ArrowUp", "Enter")),
    "empty_filled_twice": scenario([el("select", "s", style=at(10, 10))], ("focus", "s"), *keys(" "),
                                   together(*(("insert", "s", None, option) for option in OPTIONS)), SOON, FIRST, SOON,
                                   *keys("ArrowDown", "Enter")),
    "empty_filled": scenario([el("select", "s", style=at(10, 10))], ("focus", "s"), *keys(" "),
                             together(*(("insert", "s", None, option) for option in OPTIONS)), SOON, *keys("Enter")),
    "empty_filled_down": scenario([el("select", "s", style=at(10, 10))], ("focus", "s"), *keys(" "),
                                  together(*(("insert", "s", None, option) for option in OPTIONS)), SOON, *keys("ArrowDown", "Enter")),
    "long_page": changed(["ArrowDown", "ArrowDown"], together(*(("remove", f"m{i}") for i in range(5))), "PageDown", "Enter", tree=MANY),
    "long_page_added": changed(["End"], together(*(("insert", "s", "m0", el("option", f"k{i}", f"New {i}", value=f"k{i}")) for i in range(4))),
                               "PageUp", "Enter", tree=MANY),
    "chosen_by_page": changed([], ("set", "s", "value", "d"), "Enter"),
    "chosen_by_page_escape": changed([], ("set", "s", "value", "d"), "Escape"),
    "chosen_by_page_down": changed([], ("set", "s", "value", "d"), "ArrowDown", "Enter"),
    "chosen_by_page_marked": changed(["ArrowDown"], ("set", "s", "value", "d"), "Enter"),
    "chosen_and_added": changed(["ArrowDown"], together(("set", "s", "value", "d"), FIRST), "Enter"),
    "moved": changed(["ArrowDown"], ("attr", "s", "style", at(60, 40)), "ArrowDown", "Enter"),
    "sized": changed(["ArrowDown"], ("attr", "s", "size", "4"), "ArrowDown"),
    "multiple": changed(["ArrowDown"], ("attr", "s", "multiple", ""), "ArrowDown"),
}

VALUES = {
    "number": ["", "1", "-1", "+1", "1.5", ".5", "5.", "1e3", "1E3", "1e", "abc", " 1", "1 ", "0x10", "Infinity", "-0", "1e999", "01"],
    "range": ["", "0", "7", "7.4", "-5", "105", "abc", "50.5"],
    "date": ["", "2026-12-24", "2026-2-3", "2026-02-29", "2024-02-29", "0001-01-01", "0000-01-01", "275760-09-13",
             "275760-09-14", "12026-01-01", "2026-13-01", "2026-12-24T00:00", " 2026-12-24"],
    "time": ["", "09:30", "9:30", "24:00", "23:59:59", "23:59:60", "09:30:00", "09:30:00.5", "09:30:00.500", "09:30:00.1234", "09:30:05.120"],
    "month": ["", "2026-12", "2026-1", "2026-13", "0000-01", "12026-12"],
    "week": ["", "2026-W01", "2026-W53", "2025-W53", "2026-W1", "2026-W54", "2020-W53", "2026-w01"],
    "datetime-local": ["", "2026-12-24T09:30", "2026-12-24 09:30", "2026-12-24T09:30:00", "2026-12-24T09:30:05.5", "2026-12-24", "2026-02-30T01:00"],
    "color": ["", "#ff0000", "#FF00AA", "#f0a", "red", "ff0000", "#ff000080", "rgb(1, 2, 3)", "transparent"],
    "email": ["", " a@b.c ", "a\nb"], "url": [" https://x.y "], "text": ["a\r\nb"],
}
VALUE_ATTRIBUTES = {
    "range": [{}, {"min": "10", "max": "20", "step": "3"}, {"min": "20", "max": "10"}, {"step": "any"},
              {"min": "0", "max": "1", "step": "0.25"}],
}

BOXES = {
    "select_empty": "<select></select>",
    "select_one": "<select><option>AAAA</option></select>",
    "select_widest": "<select><option>A<option>AAAAAAAA<option>AA</select>",
    "select_group": "<select><optgroup label='AAAAAAAAAA'><option>AA</optgroup></select>",
    "select_label": "<select><option label='AAAAAA'>A</option></select>",
    "select_padded": "<select style='padding: 5px 10px; border: 3px solid'><option>AAAA</select>",
    "select_content_box": "<select style='box-sizing: content-box; padding: 5px'><option>AAAA</select>",
    "select_height": "<select style='height: 60px'><option>AAAA</select>",
    "select_none": "<select style='appearance: none'><option>AAAA</select>",
    "select_plain": "<select style='appearance: none; padding: 0; border: 0'><option>AAAA</select>",
    "select_line_height": "<select style='line-height: 50px'><option>AAAA</select>",
    "listbox": "<select size='3'><option>AAAA<option>AA<option>AAAAAA<option>A</select>",
    "listbox_multiple": "<select multiple><option>AAAA<option>AA</select>",
    "listbox_group": "<select multiple><optgroup label='BBB'><option>AAAA<option>AA</optgroup></select>",
    "number": "<input type='number'>", "number_size": "<input type='number' size='5'>",
    "number_range": "<input type='number' min='0' max='100'>",
    "number_step": "<input type='number' min='0' max='100' step='0.25'>",
    "file": "<input type='file'>", "file_multiple": "<input type='file' multiple>",
    "color": "<input type='color'>", "range": "<input type='range'>",
    "date": "<input type='date'>", "date_value": "<input type='date' value='2026-01-05'>",
    "time": "<input type='time'>", "time_value": "<input type='time' value='13:05'>",
    "time_seconds": "<input type='time' value='13:05:07' step='1'>",
    "time_midnight": "<input type='time' value='00:00'>",
    "month": "<input type='month'>", "month_value": "<input type='month' value='2026-01'>",
    "week": "<input type='week'>", "week_value": "<input type='week' value='2026-W05'>",
    "datetime": "<input type='datetime-local'>",
    "datetime_value": "<input type='datetime-local' value='2026-01-05T13:05'>",
    "popover_auto": "<div popover id='show'><div style='width: 100px; height: 50px'></div></div>",
    "popover_text": "<div popover id='show'>AAAA</div>",
    "popover_wide": "<div popover id='show'><div style='width: 3000px; height: 50px'></div></div>",
    "popover_placed": "<div popover id='show' style='inset: auto; left: 30px; top: 40px; margin: 0'>AAAA</div>",
    "popover_dialog": "<dialog popover id='show'>AAAA</dialog>",
}

SCRIPT = """
window.div = (() => {
  const spec = SCENARIO;
  let log = [];
  const QUIET = ["keydown", "mousedown", "pointerdown", "pointerup", "mouseup", "keypress", "keyup", "focusin", "focusout"];
  const build = node => {
    if (typeof node === "string") return document.createTextNode(node);
    const [tag, attributes, ...children] = node;
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    for (const child of children) element.append(build(child));
    return element;
  };
  document.body.style.margin = "0";
  document.body.replaceChildren(...spec.tree.map(build));
  const get = id => document.getElementById(id);
  for (const type of ["beforetoggle", "toggle", "cancel", "close", "command", "input", "change", "click", "submit", "keydown", "mousedown",
                      "pointerdown", "pointerup", "mouseup", "keypress", "keyup", "focusin", "focusout"])
    window.addEventListener(type, event => {
      const id = event.target.id || event.target.localName || "document";
      if (spec.on[`${type}:${id}`] === "preventDefault") event.preventDefault();
      if (QUIET.includes(type) && !(spec.trace || []).includes(type)) return;
      const entry = [type, id];
      if (type === "beforetoggle" || type === "toggle") entry.push(`${event.oldState}>${event.newState}`);
      if (type === "beforetoggle") entry.push(event.cancelable);
      if (type === "beforetoggle" || type === "toggle") entry.push(event.source ? event.source.id : null);
      if (type === "command") entry.push(event.command, event.source && event.source.id, event.cancelable);
      if (type === "submit") event.preventDefault();
      log.push(entry);
    }, true);
  const plain = value => value instanceof Element ? value.id : value;
  const attempt = action => {
    try { const result = action(); return result === undefined ? null : plain(result); }
    catch (error) { return `${error.name}`; }
  };
  const call = (id, method, args) => attempt(() => get(id)[method](...args.map(
    arg => arg && arg.source ? {source: get(arg.source)} : arg)));
  return {
    point: id => { const r = get(id).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; },
    run: ([operation, ...args]) => {
      switch (operation) {
        case "call": return call(args[0], args[1], args.slice(2));
        case "batch": args.forEach(([id, method, ...rest]) => call(id, method, rest)); return null;
        case "focus": get(args[0]).focus(); return null;
        case "blur": get(args[0]).blur(); return null;
        case "select": get(args[0]).select(); return null;
        case "attr": args[2] === null ? get(args[0]).removeAttribute(args[1]) : get(args[0]).setAttribute(args[1], args[2]); return null;
        case "set": return attempt(() => { get(args[0])[args[1]] = args[2]; });
        case "remove": get(args[0]).remove(); return null;
        case "insert": get(args[0]).insertBefore(typeof args[2] === "string" ? get(args[2]) : build(args[2]), args[1] && get(args[1])); return null;
        case "text": get(args[0]).textContent = args[1]; return null;
        case "together": args.forEach(([operation, ...rest]) => div.run([operation, ...rest])); return null;
        case "read_number": return get(args[0]).valueAsNumber;
        case "read": return null;
      }
      throw new Error(operation);
    },
    take: () => {
      const values = {};
      for (const c of document.querySelectorAll("input, select")) {
        values[c.id] = c.multiple ? Array.from(c.selectedOptions, o => o.value) : c.value;
        if (c.localName === "select" && !c.multiple) values[c.id + ".index"] = c.selectedIndex;
        if (c.type === "number" || c.type === "date") values[c.id + ".bad"] = c.validity.badInput;
      }
      const record = { events: log, open: Array.from(document.querySelectorAll(":popover-open"), e => e.id),
        focus: document.activeElement === document.body ? null : document.activeElement.id, values };
      const expanded = Array.from(document.querySelectorAll("select:open, input:open"), e => e.id);
      if (expanded.length) record.expanded = expanded;
      log = [];
      return record;
    }
  };
})(); 0
"""
FRAMES = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 0))))"

VALUE_SCRIPT = """
(([values, attributes]) => {
  const result = {};
  for (const [type, texts] of Object.entries(values)) {
    result[type] = (attributes[type] || [{}]).map(set => ({attributes: set, values: texts.map(text => {
      const input = document.createElement("input");
      input.type = type;
      for (const [name, value] of Object.entries(set)) input.setAttribute(name, value);
      input.value = text;
      const number = input.valueAsNumber;
      return [text, input.value, Number.isNaN(number) ? null : number];
    })}));
  }
  return result;
})(ARGUMENT)
"""


class Page:
    def __init__(self, browser):
        self.browser = browser
        self.buttons = 0
        self.settle = False

    def mouse(self, kind: str, x: float, y: float, button="none", count=0, modifiers=0) -> None:
        self.browser.client.command("Input.dispatchMouseEvent", {
            "type": kind, "x": x, "y": y, "button": button, "buttons": self.buttons,
            "clickCount": count, "modifiers": modifiers})

    def pointer(self, operation: str, x: float, y: float, modifiers: int = 0) -> None:
        self.mouse("mouseMoved", x, y, "left" if self.buttons else "none", modifiers=modifiers)
        if operation in ("press", "click"):
            self.buttons = 1
            self.mouse("mousePressed", x, y, "left", 1, modifiers)
        if operation in ("release", "click"):
            self.buttons = 0
            self.mouse("mouseReleased", x, y, "left", 1, modifiers)

    def step(self, step: list):
        operation, *args = step
        if operation == "key":
            name, *rest = args
            modifiers = sum(MODIFIERS[m] for m in (rest[0] if rest else []))
            code, virtual, text = KEYS.get(name) or (
                f"Digit{name}" if name.isdigit() else f"Key{name.upper()}", ord(name.upper()), name)
            key = {"key": name, "code": code, "windowsVirtualKeyCode": virtual,
                   "nativeVirtualKeyCode": virtual, "modifiers": modifiers}
            typed = {"type": "keyDown", "text": text} if text and not modifiers & 3 else {"type": "rawKeyDown"}
            self.browser.client.command("Input.dispatchKeyEvent", {**typed, **key})
            if self.settle:
                # A closed picker's `change` comes later than the key that closed it.
                self.browser.evaluate(FRAMES, await_promise=True)
            self.browser.client.command("Input.dispatchKeyEvent", {"type": "keyUp", **key})
        elif operation == "wait":
            self.browser.evaluate(f"new Promise(r => setTimeout(r, {args[0]}))", await_promise=True)
        elif operation in ("right_press", "right_release"):
            x, y = self.browser.evaluate(f"div.point({json.dumps(args[0])})")
            self.buttons = 2 if operation == "right_press" else 0
            self.mouse("mousePressed" if self.buttons else "mouseReleased", x, y, "right", 1)
        elif operation == "wheel_at":
            self.browser.client.command("Input.dispatchMouseEvent", {
                "type": "mouseWheel", "x": args[0], "y": args[1], "deltaX": 0, "deltaY": args[2]})
        elif operation.endswith("_at"):
            self.pointer(operation[:-3], *args)
        elif operation in ("click", "press", "release", "move"):
            x, y = self.browser.evaluate(f"div.point({json.dumps(args[0])})")
            self.pointer(operation, x, y, sum(MODIFIERS[m] for m in (args[1] if len(args) > 1 else [])))
        else:
            return self.browser.evaluate(f"div.run({json.dumps(step)})")
        return None


def scenarios(chrome: Path, directory: Path, specs: dict) -> dict:
    page = directory / "page.html"
    page.write_text("<!DOCTYPE html><html><head></head><body></body></html>", encoding="utf-8")
    records = {}
    with offsets.LinuxChrome(chrome) as browser:
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, spec in specs.items():
            browser.load(page)
            browser.evaluate(SCRIPT.replace("SCENARIO", json.dumps(spec)))
            browser.evaluate(FRAMES, await_promise=True)
            state = Page(browser)
            state.settle = "keyup" in spec.get("trace", [])
            records[name] = []
            for step in spec["steps"]:
                result = state.step(step)
                browser.evaluate(FRAMES, await_promise=True)
                record = browser.evaluate("div.take()")
                if result is not None:
                    record["result"] = result
                records[name].append(record)
            if state.buttons:
                raise RuntimeError(f"{name} leaves a button pressed")
            state.mouse("mouseMoved", offsets.WIDTH - 1, offsets.HEIGHT - 1)
    return records


def fields(browser, root: dict) -> list:
    """The text and box of each leaf in an input's user agent shadow tree."""
    found = []

    def walk(node: dict) -> None:
        if node["nodeName"] == "STYLE":
            return
        attributes = dict(zip(*[iter(node.get("attributes", []))] * 2))
        children = node.get("shadowRoots", []) + node.get("children", [])
        if node["nodeType"] == 1 and node is not root and not any(c["nodeType"] == 1 for c in children):
            text = "".join(c.get("nodeValue", "") for c in children)
            try:
                quad = browser.client.command("DOM.getBoxModel", {"nodeId": node["nodeId"]})["model"]["border"]
                box = [quad[0], quad[1], quad[2] - quad[0], quad[5] - quad[1]]
            except Exception:  # not rendered
                box = None
            found.append([attributes.get("pseudo") or attributes.get("id"), text, box])
        for child in children:
            walk(child)

    walk(root)
    return found


def boxes(chrome: Path, directory: Path) -> dict:
    font = base64.b64encode(AHEM.read_bytes()).decode()
    page = directory / "boxes.html"
    records = {}
    with offsets.LinuxChrome(chrome) as browser:
        for name, markup in BOXES.items():
            page.write_text(
                "<!DOCTYPE html><style>@font-face { font-family: A; src: url(data:font/ttf;base64," + font +
                ") } body { margin: 0 } input, select, div, dialog { font: 20px A }"
                " input::-webkit-datetime-edit { font: 20px A }</style>" + markup, encoding="utf-8")
            browser.load(page)
            browser.evaluate("document.fonts.load('20px A').then(() => document.getElementById('show')?.showPopover())",
                             await_promise=True)
            browser.evaluate(FRAMES, await_promise=True)
            record = browser.evaluate("""(() => {
              const e = document.getElementById('show') || document.querySelector('input, select');
              const box = e => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; };
              const s = getComputedStyle(e);
              const record = {box: box(e), padding: s.padding, border: s.borderWidth, display: s.display};
              const options = Array.from(e.querySelectorAll('option, optgroup'), box);
              if (e.multiple || e.size > 1) record.options = options;
              if (e.id === 'show') {
                const b = getComputedStyle(e, '::backdrop');
                Object.assign(record, {position: s.position, overflow: s.overflow, color: s.color,
                  background: s.backgroundColor, margin: s.margin, inset: s.inset,
                  backdrop: [b.display, b.position, b.backgroundColor, b.pointerEvents, b.inset]});
              }
              return record; })()""")
            browser.client.command("DOM.enable")
            document = browser.client.command("DOM.getDocument", {"depth": -1, "pierce": True})["root"]

            def find(node):
                if node["nodeName"] == "INPUT":
                    return node
                for child in node.get("children", []):
                    if (hit := find(child)) is not None:
                        return hit
                return None

            control = find(document)
            if control is not None:
                record["fields"] = fields(browser, control)
            records[name] = record
        page.write_text("<!DOCTYPE html><style>[popover]::backdrop { background: red; pointer-events: auto }"
                        "</style><div popover id='show'>x</div>", encoding="utf-8")
        browser.load(page)
        records["popover_author_backdrop"] = browser.evaluate(
            "(() => { const e = document.getElementById('show'); e.showPopover(); const b = getComputedStyle(e, '::backdrop');"
            " return [b.backgroundColor, b.pointerEvents]; })()")
    return records


# The spin button of a number field: the field's attributes, and where the pointer is and whether it presses.
SPIN_SMALL = "left: 10px; top: 10px; width: 100px; height: 20px; font: 13px Arial"
SPIN_LARGE = "left: 10px; top: 10px; width: 100px; height: 40px; font: 30px Arial"
SPINS = {
    "rest": (SPIN_SMALL, "", None, False), "hover_field": (SPIN_SMALL, "", (30, 22), False),
    "hover_up": (SPIN_SMALL, "", (106, 19), False), "hover_down": (SPIN_SMALL, "", (106, 26), False),
    "press_up": (SPIN_SMALL, "", (106, 19), True), "press_down": (SPIN_SMALL, "", (106, 26), True),
    "focus": (SPIN_SMALL, "autofocus", None, False), "disabled": (SPIN_SMALL, "disabled", (106, 19), False),
    "readonly": (SPIN_SMALL, "readonly", (106, 19), False), "dark": (SPIN_SMALL + "; color-scheme: dark", "", (30, 22), False),
    "dark_up": (SPIN_SMALL + "; color-scheme: dark", "", (106, 19), False),
    "dark_press": (SPIN_SMALL + "; color-scheme: dark", "", (106, 19), True),
    "textfield": (SPIN_SMALL + "; appearance: textfield", "", (106, 19), False),
    "large": (SPIN_LARGE, "", (30, 22), False), "large_up": (SPIN_LARGE, "", (106, 25), False),
    "large_down": (SPIN_LARGE, "", (106, 40), False), "large_press": (SPIN_LARGE, "", (106, 40), True),
    "none": (SPIN_SMALL + "; appearance: none", "", (30, 22), False),
    "zoom": (SPIN_SMALL + "; left: 5px; zoom: 2", "", (60, 40), False),
    "own_look": (SPIN_SMALL + "; border: 1px solid; background: #808080", "", (30, 22), False),
    "focus_left": (SPIN_SMALL, "", (30, 22), "leave"),
    **{f"font_{size}": (f"left: 10px; top: 10px; width: 100px; height: 60px; font: {size}px Arial", "", (30, 40), False)
       for size in (4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 36, 50)},
}


# The edge of other fields under the pointer, which the same picture shows.
for _kind in ("text", "date", "search", "password"):
    SPINS[f"ring_{_kind}_pressed"] = (SPIN_SMALL + "; outline: revert", f"type='{_kind}' data-", (30, 22), True)
    SPINS[f"ring_{_kind}_left"] = (SPIN_SMALL + "; outline: revert", f"type='{_kind}' data-", (30, 22), "leave")
    SPINS[f"edge_{_kind}"] = (SPIN_SMALL, f"type='{_kind}' data-", (30, 22), False)
    SPINS[f"edge_{_kind}_pressed"] = (SPIN_SMALL, f"type='{_kind}' data-", (30, 22), True)


def spins(chrome: Path, directory: Path) -> dict:
    records = {}
    page = directory / "spin.html"
    for name, (style, attributes, at, pressed) in SPINS.items():
        with offsets.LinuxChrome(chrome) as browser:
            page.write_text("<!DOCTYPE html><style>body { margin: 0 } input { position: absolute; margin: 0; outline: 0 }"
                            f"</style><input {attributes} type='number' value='3' style='{style}'>", encoding="utf-8")
            browser.load(page)
            driver = Page(browser)
            if at:
                driver.pointer("move", 5, 5)
                driver.pointer("move", *at)
                driver.pointer("press" if pressed else "move", *at)
            if pressed == "leave":
                driver.pointer("release", *at)
                driver.pointer("move", 300, 200)
            browser.evaluate(FRAMES, await_promise=True)
            clip = [96, 12, 20, 64]
            if "zoom" in style:
                clip = [192, 20, 40, 64]
            shot = browser.client.command("Page.captureScreenshot", {"format": "png", "clip": {
                "x": clip[0], "y": clip[1], "width": clip[2], "height": clip[3], "scale": 1}})["data"]
            rows = browser.evaluate("""(async () => {
              const image = new Image(); image.src = 'data:image/png;base64,SHOT'; await image.decode();
              const canvas = new OffscreenCanvas(image.width, image.height), context = canvas.getContext('2d');
              context.drawImage(image, 0, 0);
              const data = context.getImageData(0, 0, image.width, image.height).data, rows = [];
              // Two digits a pixel in a gray picture, six in a coloured one.
              const gray = data.every((level, at) => at % 4 === 3 || level === data[at - at % 4]);
              for (let y = 0; y < image.height; y++) {
                let row = '';
                for (let x = 0; x < image.width; x++) {
                  const at = 4 * (y * image.width + x);
                  for (let channel = 0; channel < (gray ? 1 : 3); channel++)
                    row += data[at + channel].toString(16).padStart(2, '0');
                }
                rows.push(row);
              }
              return rows; })()""".replace("SHOT", shot), await_promise=True)
            records[name] = {"style": style, "attributes": attributes, "pointer": at, "pressed": pressed, "clip": clip,
                             "rows": rows}
    return records


def values(chrome: Path, directory: Path) -> dict:
    page = directory / "values.html"
    page.write_text("<!DOCTYPE html>", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        return browser.evaluate(VALUE_SCRIPT.replace("ARGUMENT", json.dumps([VALUES, VALUE_ATTRIBUTES])))


def twice(capture):
    first, second = capture(), capture()
    if first != second:
        for name in first:
            if first[name] != second[name]:
                print(name, json.dumps(first[name]), json.dumps(second[name]), sep="\n", file=sys.stderr)
        raise RuntimeError("the two captures differ")
    return first


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    parser.add_argument("--only", choices=["popovers", "controls", "pickers", "lists", "values", "boxes", "spins"])
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="div-native-popups-") as name:
        directory = Path(name)
        empty = directory / "empty.html"
        empty.write_text("<!DOCTYPE html>", encoding="utf-8")
        with offsets.LinuxChrome(args.chrome) as browser:
            browser.load(empty)
            viewport = browser.evaluate("[innerWidth, innerHeight]")
        for part, specs in [("popovers", POPOVERS), ("controls", CONTROLS), ("pickers", PICKERS), ("lists", LISTS), ("values", None), ("boxes", BOXES),
                            ("spins", None)]:
            if args.only not in (None, part):
                continue
            if part in ("popovers", "controls", "pickers", "lists"):
                records = twice(lambda: scenarios(args.chrome, directory, specs))
                content = {key: {**spec, "records": records[key]} for key, spec in specs.items()}
            else:
                capture = {"values": values, "boxes": boxes, "spins": spins}[part]
                content = twice(lambda: capture(args.chrome, directory))
                if part == "boxes":
                    content = {key: {"html": BOXES.get(key), "record": value} for key, value in content.items()}
            platform = offsets.mac_chrome.PLATFORM
            path = args.output / f"{part}-{platform}.json"
            lines = ",\n".join(f"  {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)}"
                               for key, value in content.items())
            path.write_text(f'{{\n "chromium": "{offsets.CHROMIUM_VERSION}",\n "platform": "{platform}",\n'
                            f' "viewport": {viewport},\n "cases": {{\n{lines}\n }}\n}}\n', encoding="utf-8", newline="\n")
            print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
