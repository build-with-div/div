#!/usr/bin/env python3
"""Capture pinned Chromium 147's copy, cut, paste and `maxlength` in text
controls.

Each scenario puts one control on a fresh page, focuses it and applies steps.
Keys come from CDP `Input.dispatchKeyEvent`, with the editing command that the
browser window binds to each Ctrl shortcut, and composition from
`Input.imeSetComposition` and `Input.insertText`, so Chromium's own default
actions run. The clipboard is headless Chrome's private one: the script
removes `DISPLAY` and `WAYLAND_DISPLAY` from the browser's environment, so no
desktop clipboard is read or written.

Run it in a network namespace whose only interface is loopback, which CDP
needs, as the outer user: `unshare --user --map-root-user --net`, bring `lo`
up, then a nested `unshare --user --map-user=<uid> --map-group=<gid>`; an
outside connect must fail.

Steps:

- `["clipboard", text]`: write the clipboard.
- `["value", text]`: set `value`.
- `["select", start, end]`: `setSelectionRange` in UTF-16 units.
- `["attr", name, value]`: set an attribute; null removes it.
- `["key", name]`: press and release a key; `Ctrl+`, `Shift+` prefixes.
- `["type", text]`: one key press per code point.
- `["compose", text]`: replace the composition's preview.
- `["commit", text]`: commit `text` as an input method does.
- `["blur"]`, `["focus"]`: `blur()`, `focus()`.
- `["listen", name]`: add the listener named in `LISTENERS`.

A control with `markup` keeps the value its markup gives it, and the button
before it has the focus at first.

After each step the capture records the control's `value`, its selection in
UTF-16 units (null where the type has none), the clipboard's text and the
`beforeinput`, `input`, `composition*` and `change` events as
`[type, inputType, data, value at the event]`. Each capture runs twice and
must match. The test `crates/divui/tests/text_entry_oracle.rs` replays the
JSON through Div.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/text-entry-v1/chromium-linux.json"

LISTENERS = {
    # The app cancels the shortcut.
    "cancel-keydown": "field.addEventListener('keydown', e => e.preventDefault())",
    # The app writes the clipboard itself and cancels the shortcut.
    "write-and-cancel-keydown":
        "field.addEventListener('keydown', e => { if (e.key !== 'Control') {"
        " navigator.clipboard.writeText('from app'); e.preventDefault(); } })",
    # The app writes the clipboard and leaves the default action alone.
    "write-in-keydown":
        "field.addEventListener('keydown', e => { if (e.key !== 'Control')"
        " navigator.clipboard.writeText('from app'); })",
    # The app writes the clipboard after a cut's edit.
    "write-in-input":
        "field.addEventListener('input', () => { navigator.clipboard.writeText('from app'); })",
    "cancel-beforeinput": "field.addEventListener('beforeinput', e => e.preventDefault())",
    "cancel-compositionstart":
        "field.addEventListener('compositionstart', e => e.preventDefault())",
    "cancel-compositionupdate":
        "field.addEventListener('compositionupdate', e => e.preventDefault())",
    # The app takes the focus away while an input method edits.
    "blur-in-beforeinput": "field.addEventListener('beforeinput', () => field.blur())",
    "blur-in-input": "field.addEventListener('input', () => field.blur())",
    "blur-in-compositionstart":
        "field.addEventListener('compositionstart', () => field.blur())",
    "blur-in-compositionupdate":
        "field.addEventListener('compositionupdate', () => field.blur())",
}

# Every code point that a value rule might treat differently.
LINES = "a\r\nb\nc"
CONTROLS = "a\tb\u000bc\u000cd\u2028e\u2029f\u0085g\rh\n"
ASTRAL = "\U0001F600"
COMBINING = "e\u0301"
FAMILY = "\U0001F469\u200d\U0001F4BB"

INPUT_TYPES = ["text", "search", "tel", "url", "email", "password", "number"]


def control(type_: str, **attributes) -> dict:
    """An element description: tag, attributes and starting value."""
    value = attributes.pop("value", "")
    if type_ == "textarea":
        return {"tag": "textarea", "attributes": attributes, "value": value}
    return {"tag": "input", "attributes": {"type": type_, **attributes}, "value": value}


def shortcut_scenarios() -> dict:
    out = {}
    kept = ["clipboard", "kept"]
    for type_ in ["text", "textarea", "password"]:
        field = control(type_, value="hello")
        for key in ["Ctrl+c", "Ctrl+x"]:
            name = {"Ctrl+c": "copy", "Ctrl+x": "cut"}[key]
            out[f"{name}_caret_{type_}"] = [field, [kept, ["select", 3, 3], ["key", key]]]
            out[f"{name}_selection_{type_}"] = [field, [kept, ["select", 1, 3], ["key", key]]]
        out[f"copy_empty_{type_}"] = [control(type_), [kept, ["key", "Ctrl+c"], ["key", "Ctrl+x"]]]
        out[f"legacy_keys_{type_}"] = [field, [
            kept, ["select", 1, 3], ["key", "Ctrl+Insert"], ["select", 5, 5],
            ["key", "Shift+Insert"], kept, ["select", 0, 2], ["key", "Shift+Delete"],
            ["select", 0, 0], ["key", "Shift+Delete"]]]
    for key, name in [("Ctrl+c", "copy"), ("Ctrl+x", "cut")]:
        out[f"{name}_readonly"] = [control("text", value="hello", readonly=""),
                                   [kept, ["select", 1, 3], ["key", key]]]
        out[f"{name}_cancelled"] = [control("text", value="hello"), [
            ["listen", "cancel-keydown"], kept, ["select", 1, 3], ["key", key]]]
        out[f"{name}_app_write_cancelled"] = [control("text", value="hello"), [
            ["listen", "write-and-cancel-keydown"], kept, ["select", 1, 3], ["key", key]]]
        out[f"{name}_app_write_caret"] = [control("text", value="hello"), [
            ["listen", "write-in-keydown"], kept, ["select", 3, 3], ["key", key]]]
    out["cut_app_write_after"] = [control("text", value="hello"), [
        ["listen", "write-in-input"], kept, ["select", 1, 3], ["key", "Ctrl+x"]]]
    out["cut_beforeinput_cancelled"] = [control("text", value="hello"), [
        ["listen", "cancel-beforeinput"], kept, ["select", 1, 3], ["key", "Ctrl+x"]]]
    out["paste_readonly"] = [control("text", value="hello", readonly=""),
                             [kept, ["select", 1, 3], ["key", "Ctrl+v"]]]
    out["paste_cancelled"] = [control("text", value="hello"), [
        ["listen", "cancel-keydown"], kept, ["key", "Ctrl+v"]]]
    out["paste_beforeinput_cancelled"] = [control("text", value="hello"), [
        ["listen", "cancel-beforeinput"], kept, ["key", "Ctrl+v"]]]
    out["cut_number"] = [control("number", value="123"), [
        kept, ["key", "Ctrl+a"], ["key", "Ctrl+x"]]]
    out["cut_email"] = [control("email", value="a@b"), [
        kept, ["key", "Ctrl+c"], ["key", "Ctrl+a"], ["key", "Ctrl+x"]]]
    return out


def paste_scenarios() -> dict:
    out = {}
    # What the field shows can differ from `value`: select all and copy it.
    shown = [["key", "Ctrl+a"], ["clipboard", "kept"], ["key", "Ctrl+c"]]
    for type_ in INPUT_TYPES + ["textarea"]:
        field = control(type_)
        for name, text in [("lines", LINES), ("controls", CONTROLS), ("spaces", "  a b  "),
                           ("ends", "\r\n\nx\n\r\n"), ("only_newline", "\n"), ("nothing", "")]:
            out[f"paste_{name}_{type_}"] = [field, [["clipboard", text], ["key", "Ctrl+v"], *shown]]
    for name, text in [("mixed", "a1b2"), ("lines", "1\r\n2\n3"), ("exponent", "-1.5e+3"),
                       ("signs", "1-2"), ("points", "1.2.3"), ("bad", "1e"), ("spaces", " 42 "),
                       ("comma", "1,234.5"), ("fullwidth", "\uff11\uff12")]:
        out[f"number_paste_{name}"] = [control("number"),
                                       [["clipboard", text], ["key", "Ctrl+v"], *shown]]
        out[f"number_type_{name}"] = [control("number"),
                                      [["type", text.replace("\r\n", "").replace("\n", "")],
                                       *shown]]
    out["number_paste_middle"] = [control("number", value="12"), [
        ["key", "Home"], ["key", "ArrowRight"], ["clipboard", "-3e."], ["key", "Ctrl+v"], *shown]]
    out["number_type_middle"] = [control("number", value="12"), [
        ["key", "Home"], ["type", "-"], ["type", "-"], ["key", "End"], ["type", "e"],
        ["type", "+5"], ["type", ".5"], *shown]]
    for text in ["1e2e3", "e5", "E5", "+", "+5", "+-1", "1++", "1e--2", "1e-+2", ".e", ".5", "1e.5",
                 "5.e2", "--1", "1.", "1.e", "-.5", "1e5.", "1e5-", "1e5+2", "1e+2-", "1-e--", "1-e-2", "1-e-2-"]:
        out[f"number_sequence_{text}"] = [control("number"), [["type", text], *shown]]
    for text, start in [(".", "1e5"), ("e", "1.5"), ("-", "1e5"), (".", "1.5"), ("e", "1e5")]:
        out[f"number_first_{text}_{start}"] = [control("number", value=start), [
            ["key", "Home"], ["type", text], *shown]]
    out["paste_over_selection"] = [control("text", value="hello"), [
        ["clipboard", LINES], ["select", 1, 3], ["key", "Ctrl+v"]]]
    out["paste_newline_over_selection"] = [control("text", value="hello"), [
        ["clipboard", "\n"], ["select", 1, 3], ["key", "Ctrl+v"]]]
    out["paste_nothing_over_selection"] = [control("text", value="hello"), [
        ["clipboard", ""], ["select", 1, 3], ["key", "Ctrl+v"]]]
    out["type_spaces_email"] = [control("email"), [["type", " a b "], *shown]]
    out["type_spaces_url"] = [control("url"), [["type", " a b "], *shown]]
    out["compose_lines_text"] = [control("text"), [["compose", "a\nb"], ["commit", "c\r\nd"]]]
    out["compose_number"] = [control("number"), [["compose", "1a"], ["commit", "2b"], *shown]]
    return out


def limit_scenarios() -> dict:
    out = {}
    for type_ in INPUT_TYPES + ["textarea"]:
        out[f"max_type_{type_}"] = [control(type_, maxlength="3"),
                                    [["type", "1"], ["type", "2"], ["type", "3"], ["type", "4"]]]
        out[f"max_paste_{type_}"] = [control(type_, maxlength="3"),
                                     [["clipboard", "12345"], ["key", "Ctrl+v"],
                                      ["key", "Ctrl+v"]]]
    five = control("text", value="hello", maxlength="5")
    out["max_type_over_selection"] = [five, [["select", 1, 3], ["type", "x"], ["type", "y"],
                                            ["type", "z"]]]
    out["max_paste_over_selection"] = [five, [["clipboard", "WXYZ"], ["select", 1, 3],
                                              ["key", "Ctrl+v"]]]
    out["max_paste_newlines"] = [control("text", maxlength="4"),
                                 [["clipboard", "a\r\nb\nc"], ["key", "Ctrl+v"]]]
    out["max_paste_newlines_textarea"] = [control("textarea", maxlength="4"),
                                          [["clipboard", "a\r\nb\nc"], ["key", "Ctrl+v"]]]
    out["max_enter_textarea"] = [control("textarea", value="ab", maxlength="3"),
                                 [["key", "Enter"], ["key", "Enter"], ["type", "x"]]]
    out["max_newline_value_textarea"] = [control("textarea", value="a\nb", maxlength="4"),
                                         [["type", "x"], ["type", "y"]]]
    for kind in ["text", "textarea"]:
        for name, text in [("astral", ASTRAL), ("combining", COMBINING), ("family", FAMILY),
                           ("crlf", "\r\n")]:
            for limit in range(1, 6):
                field = control(kind, value="a", maxlength=str(limit))
                out[f"max_{name}_paste_{limit}_{kind}"] = [
                    field, [["clipboard", text + "b"], ["key", "Ctrl+v"]]]
        for name, text in [("astral", ASTRAL), ("combining", COMBINING)]:
            for limit in (1, 2, 3):
                field = control(kind, value="a", maxlength=str(limit))
                out[f"max_{name}_type_{limit}_{kind}"] = [field, [["type", text]]]
    # A combining mark joins the character already there.
    out["max_combining_joins"] = [control("text", value="e", maxlength="1"),
                                  [["clipboard", "\u0301"], ["key", "Ctrl+v"]]]
    out["max_combining_joins_2"] = [control("text", value="e", maxlength="2"),
                                    [["clipboard", "\u0301x"], ["key", "Ctrl+v"]]]
    for kind in ["text", "textarea"]:
        long = control(kind, value="programmatic", maxlength="5")
        out[f"max_longer_value_{kind}"] = [long, [
            ["type", "x"], ["key", "Backspace"], ["type", "x"], ["select", 0, 3],
            ["type", "y"], ["select", 0, 9], ["type", "z"], ["type", "w"]]]
        out[f"max_longer_value_paste_{kind}"] = [long, [
            ["clipboard", "XYZ"], ["select", 0, 8], ["key", "Ctrl+v"], ["select", 0, 5],
            ["key", "Ctrl+v"]]]
        out[f"max_set_longer_{kind}"] = [control(kind, maxlength="3"),
                                         [["value", "abcdef"], ["type", "x"], ["value", "ab"],
                                          ["type", "x"], ["type", "y"]]]
        out[f"max_compose_{kind}"] = [control(kind, value="ab", maxlength="4"), [
            ["compose", "x"], ["compose", "xy"], ["compose", "xyz"], ["compose", "xyzw"],
            ["commit", "XYZW"]]]
        out[f"max_compose_shorter_{kind}"] = [control(kind, value="ab", maxlength="4"), [
            ["compose", "xyzw"], ["commit", "X"], ["type", "yz"]]]
        out[f"max_compose_full_{kind}"] = [control(kind, value="abcd", maxlength="4"), [
            ["compose", "x"], ["compose", "xy"], ["commit", "XY"]]]
        out[f"max_compose_selection_{kind}"] = [control(kind, value="abcd", maxlength="4"), [
            ["select", 1, 3], ["compose", "x"], ["compose", "xyz"], ["commit", "XYZ"]]]
        out[f"max_compose_middle_{kind}"] = [control(kind, value="abcd", maxlength="6"), [
            ["select", 2, 2], ["compose", "xyzw"], ["commit", "XYZW"]]]
        out[f"max_compose_blur_{kind}"] = [control(kind, value="ab", maxlength="4"), [
            ["compose", "xyzw"], ["blur"]]]
        out[f"max_compose_cancel_{kind}"] = [control(kind, value="ab", maxlength="4"), [
            ["compose", "xyzw"], ["compose", ""]]]
        out[f"max_compose_longer_{kind}"] = [control(kind, value="abcdef", maxlength="4"), [
            ["compose", "x"], ["commit", "X"]]]
        out[f"max_compose_astral_{kind}"] = [control(kind, value="ab", maxlength="3"), [
            ["compose", ASTRAL], ["commit", ASTRAL]]]
        out[f"max_commit_only_{kind}"] = [control(kind, value="ab", maxlength="4"),
                                          [["commit", "XYZW"]]]
    for value in ["3", " 3", "3 ", "+3", "-3", "3.9", "3x", "x3", "", "0", "00", "-0",
                  "2147483647", "2147483648", "99999999999999999999", "\t3", "\u00a03"]:
        out[f"max_attribute_{value!r}"] = [control("text", maxlength=value),
                                           [["clipboard", "abcdef"], ["key", "Ctrl+v"]]]
    out["max_attribute_changes"] = [control("text"), [
        ["type", "ab"], ["attr", "maxlength", "3"], ["type", "cd"],
        ["attr", "maxlength", None], ["type", "ef"]]]
    out["max_type_changes"] = [control("number", maxlength="2"), [
        ["type", "123"], ["attr", "type", "text"], ["type", "4"]]]
    out["max_undo"] = [control("text", maxlength="3"), [
        ["clipboard", "abcdef"], ["key", "Ctrl+v"], ["key", "Ctrl+z"], ["key", "Ctrl+Shift+z"]]]
    return out


def undo_scenarios() -> dict:
    out = {}
    undo, redo = ["key", "Ctrl+z"], ["key", "Ctrl+Shift+z"]
    out["undo_typing"] = [control("text"), [["type", "ab cd"], undo, redo, undo, undo]]
    out["undo_after_move"] = [control("text"), [
        ["type", "abc"], ["key", "ArrowLeft"], ["type", "xy"], undo, undo, undo, redo, redo, redo]]
    out["undo_deletes"] = [control("text", value="abcdef"), [
        ["key", "Backspace"], ["key", "Backspace"], ["type", "x"], ["key", "Backspace"],
        ["key", "Home"], ["key", "Delete"], ["key", "Delete"], undo, undo, undo, undo, redo, redo,
        redo, redo]]
    out["undo_selection"] = [control("text", value="abcdef"), [
        ["select", 1, 4], ["type", "xy"], undo, redo, undo, ["key", "Backspace"], undo]]
    out["undo_paste"] = [control("text"), [
        ["type", "ab"], ["clipboard", "XY"], ["key", "Ctrl+v"], ["type", "cd"], undo, undo, undo,
        redo, redo, redo]]
    out["undo_cut"] = [control("text", value="abcdef"), [
        ["select", 1, 3], ["key", "Ctrl+x"], ["type", "z"], undo, undo, redo]]
    out["undo_value_set"] = [control("text"), [
        ["type", "ab"], ["value", "xyz"], undo, ["type", "c"], undo, undo]]
    out["undo_enter"] = [control("textarea"), [
        ["type", "ab"], ["key", "Enter"], ["type", "cd"], undo, undo, undo, redo, redo]]
    out["undo_composition"] = [control("text"), [
        ["type", "a"], ["compose", "x"], ["compose", "xy"], ["commit", "XY"], ["type", "b"], undo, undo,
        redo]]
    out["undo_blur"] = [control("text"), [["type", "ab"], ["blur"], ["focus"], ["type", "cd"], undo, undo]]
    back, forward = ["key", "Backspace"], ["key", "Delete"]
    out["undo_both_deletes"] = [control("text", value="abcdef"), [
        ["select", 3, 3], back, forward, forward, back, undo, undo, undo, undo]]
    out["undo_insert_delete_forward"] = [control("text", value="abcdef"), [
        ["select", 3, 3], ["type", "xy"], forward, ["type", "z"], undo, undo, undo]]
    out["undo_mixed"] = [control("text", value="abcdef"), [
        back, ["type", "xy"], back, back, ["type", "z"], undo, undo, undo, undo]]
    out["undo_word_deletes"] = [control("text", value="aa bb cc dd"), [
        ["key", "Ctrl+Backspace"], back, ["key", "Ctrl+Backspace"], undo, undo, undo]]
    out["undo_enter_middle"] = [control("textarea", value="abcd"), [
        ["select", 2, 2], ["type", "x"], ["key", "Enter"], ["type", "yz"], undo, undo, undo]]
    out["undo_enter_twice"] = [control("textarea"), [
        ["type", "a"], ["key", "Enter"], ["key", "Enter"], ["type", "bcd"], undo, undo, undo]]
    out["undo_new_edit"] = [control("text"), [["type", "ab"], undo, ["type", "c"], redo, undo, redo]]
    out["undo_value_redo"] = [control("text"), [["type", "ab"], undo, ["value", "xyz"], redo, undo]]
    out["undo_value_same"] = [control("text"), [["type", "ab"], ["value", "ab"], ["type", "c"], undo, undo]]
    out["undo_compose_cancel"] = [control("text", value="abcd"), [
        ["select", 1, 3], ["compose", "x"], ["compose", ""], undo, redo]]
    out["undo_max"] = [control("text", maxlength="2"), [["type", "abc"], undo, undo]]
    out["undo_number"] = [control("number"), [["type", "1-2"], undo, redo]]
    return out


def focus_scenarios() -> dict:
    """Controls that keep the value their markup gives them."""
    def fresh(tag, text="", **attributes):
        return {"tag": tag, "attributes": attributes, "value": "", "markup": text}
    tab = ["key", "Tab"]
    out = {}
    out["focus_tab_input"] = [fresh("input", type="text", value="hello"), [
        tab, ["type", "x"], ["key", "Shift+Tab"], tab, ["key", "ArrowLeft"], ["key", "Shift+Tab"], tab]]
    out["focus_tab_textarea"] = [fresh("textarea", "hello"), [
        tab, ["type", "x"], ["key", "Shift+Tab"], tab]]
    out["focus_script_input"] = [fresh("input", type="text", value="hello"), [["focus"], ["type", "x"]]]
    out["focus_script_textarea"] = [fresh("textarea", "hello\nyou"), [["focus"], ["type", "x"]]]
    out["focus_type_after_value"] = [fresh("input", value="hello"), [
        ["attr", "type", "search"], ["focus"], ["attr", "type", "password"], ["type", "x"]]]
    out["delete_nothing"] = [control("text", value="ab"), [
        ["key", "Home"], ["key", "Backspace"], ["key", "Ctrl+Backspace"], ["key", "End"],
        ["key", "Delete"], ["key", "Ctrl+Delete"], ["key", "Enter"]]]
    out["delete_lines_textarea"] = [control("textarea", value="ab  \n cd\n\nef"), [
        ["key", "Ctrl+Backspace"], ["key", "Ctrl+Backspace"], ["key", "Ctrl+Backspace"],
        ["key", "Ctrl+Backspace"], ["key", "Ctrl+Backspace"], ["key", "Ctrl+z"], ["select", 0, 0],
        ["key", "Ctrl+Delete"], ["key", "Ctrl+Delete"], ["key", "Ctrl+Delete"], ["key", "Ctrl+Delete"]]]
    out["value_lines_text"] = [control("text"), [["value", "a\r\nb\nc"], ["value", " a "]]]
    out["value_lines_email"] = [control("email"), [["value", " a\r\nb\nc "]]]
    out["value_lines_url"] = [control("url"), [["value", " a\r\nb\nc "]]]
    out["value_lines_textarea"] = [control("textarea"), [["value", "a\r\nb\rc"]]]
    out["value_number"] = [control("number"), [
        ["value", "1x"], ["value", "+5"], ["value", "5."], ["value", "-0.5e3"], ["value", ".5"], ["value", " 5"]]]
    return out


def composition_listener_scenarios() -> dict:
    """Apps that cancel an input method's events, or blur the field in them."""
    out = {}
    for name in ("cancel-beforeinput", "cancel-compositionstart", "cancel-compositionupdate",
                 "blur-in-beforeinput", "blur-in-input", "blur-in-compositionstart",
                 "blur-in-compositionupdate"):
        key = name.replace("-", "_")
        out[f"compose_{key}"] = [control("text", value="abcd"), [
            ["select", 1, 3], ["listen", name], ["compose", "x"]]]
        out[f"commit_{key}"] = [control("text", value="abcd"), [
            ["select", 1, 3], ["compose", "xy"], ["listen", name], ["commit", "XYZ"]]]
    return out


SCENARIOS = {**undo_scenarios(), **composition_listener_scenarios(), **focus_scenarios(), **shortcut_scenarios(), **paste_scenarios(), **limit_scenarios()}

PAGE = """<!DOCTYPE html><html><head></head><body><script>
"use strict";
let field = null;
let events = [];
const record = e => events.push([e.type, e.inputType ?? null, e.data ?? null, field.value]);
function start(description) {
  if (field) field.remove();
  field = document.createElement(description.tag);
  for (const [name, value] of Object.entries(description.attributes))
    field.setAttribute(name, value);
  const before = document.createElement("button");
  if (description.markup !== undefined) document.body.appendChild(before);
  document.body.appendChild(field);
  if (description.markup !== undefined) field.append(description.markup);
  else field.value = description.value;
  for (const type of ["beforeinput", "input", "change", "compositionstart",
                      "compositionupdate", "compositionend"])
    field.addEventListener(type, record);
  if (description.markup !== undefined) {
    before.focus();
    events = [];
    return document.activeElement === before && document.hasFocus();
  }
  field.focus();
  if (field.selectionEnd !== null) field.setSelectionRange(field.value.length, field.value.length);
  events = [];
  return document.activeElement === field && document.hasFocus();
}
async function read() {
  // Let the events and clipboard writes that the last input queued finish.
  await new Promise(done => setTimeout(done, 0));
  const seen = events;
  events = [];
  return {value: field.value,
          selection: field.selectionStart === null ? null
              : [field.selectionStart, field.selectionEnd],
          clipboard: await navigator.clipboard.readText(), events: seen};
}
</script></body></html>"""

KEYS = {
    "Home": ("Home", "Home", 36), "End": ("End", "End", 35),
    "ArrowRight": ("ArrowRight", "ArrowRight", 39), "ArrowLeft": ("ArrowLeft", "ArrowLeft", 37),
    "Backspace": ("Backspace", "Backspace", 8), "Delete": ("Delete", "Delete", 46),
    "Insert": ("Insert", "Insert", 45), "Tab": ("Tab", "Tab", 9), "Enter": ("Enter", "Enter", 13),
}
MODIFIERS = {"Ctrl": 2, "Shift": 8}
# The window's shortcuts, which a page never sees as bindings of its own.
COMMANDS = {"Ctrl+a": "selectAll", "Ctrl+c": "copy", "Ctrl+x": "cut", "Ctrl+v": "paste",
            "Ctrl+z": "undo", "Ctrl+Shift+z": "redo"}


def press(browser, name: str) -> None:
    *held, key = name.split("+")
    modifiers = sum(MODIFIERS[modifier] for modifier in held)
    if key in KEYS:
        key, code, vk = KEYS[key]
    else:
        code, vk = f"Key{key.upper()}", ord(key.upper())
    text = {"text": "\r", "unmodifiedText": "\r"} if key == "Enter" else {}
    event = {"key": key, "code": code, "windowsVirtualKeyCode": vk,
             "nativeVirtualKeyCode": vk, "modifiers": modifiers}
    commands = {"commands": [COMMANDS[name]]} if name in COMMANDS else {}
    browser.client.command("Input.dispatchKeyEvent", {
        "type": "keyDown" if text else "rawKeyDown", **event, **text, **commands})
    browser.client.command("Input.dispatchKeyEvent", {"type": "keyUp", **event})


def type_text(browser, text: str) -> None:
    for character in text:
        browser.client.command("Input.dispatchKeyEvent", {
            "type": "keyDown", "key": character, "text": character,
            "unmodifiedText": character})
        browser.client.command("Input.dispatchKeyEvent", {"type": "keyUp", "key": character})


def apply(browser, step: list) -> None:
    kind, *rest = step
    if kind == "clipboard":
        browser.evaluate(f"navigator.clipboard.writeText({json.dumps(rest[0])})",
                         await_promise=True)
    elif kind == "value":
        browser.evaluate(f"field.value = {json.dumps(rest[0])}")
    elif kind == "select":
        browser.evaluate(f"field.setSelectionRange({rest[0]}, {rest[1]})")
    elif kind == "attr":
        name, value = map(json.dumps, rest)
        browser.evaluate(f"{value} === null ? field.removeAttribute({name})"
                         f" : field.setAttribute({name}, {value})")
    elif kind == "key":
        press(browser, rest[0])
    elif kind == "type":
        type_text(browser, rest[0])
    elif kind == "compose":
        end = len(rest[0].encode("utf-16-le")) // 2
        browser.client.command("Input.imeSetComposition", {
            "text": rest[0], "selectionStart": end, "selectionEnd": end})
    elif kind == "commit":
        browser.client.command("Input.insertText", {"text": rest[0]})
    elif kind in ("blur", "focus"):
        browser.evaluate(f"field.{kind}()")
    elif kind == "listen":
        browser.evaluate(LISTENERS[rest[0]])
    else:
        raise ValueError(f"unknown step {kind}")


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "text-entry.html"
    page.write_text(PAGE, encoding="utf-8")
    out = {}
    with offsets.LinuxChrome(chrome) as browser:
        browser.client.command("Browser.grantPermissions", {
            "permissions": ["clipboardReadWrite", "clipboardSanitizedWrite"]})
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        # Take the focus from the address bar, which would get the shortcuts.
        browser.client.command("Page.bringToFront")
        for name, (description, steps) in SCENARIOS.items():
            browser.load(page)
            if not browser.evaluate(f"start({json.dumps(description)})"):
                raise RuntimeError(f"{name}: the control did not take focus")
            apply(browser, ["clipboard", "kept"])
            records = []
            for step in steps:
                apply(browser, step)
                records.append(browser.evaluate("read()", await_promise=True))
            out[name] = records
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    for variable in ("DISPLAY", "WAYLAND_DISPLAY"):
        os.environ.pop(variable, None)
    with tempfile.TemporaryDirectory(prefix="div-text-entry-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        differing = [name for name in first if first[name] != second[name]]
        raise RuntimeError(f"the two captures differ: {differing}")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP keys and composition, headless clipboard, no network",
        "record": ("per step: value, [selectionStart, selectionEnd], the clipboard's text, and "
                   "events as [type, inputType, data, value at the event]"),
        "listeners": LISTENERS,
        "scenarios": {name: {"control": description, "steps": steps, "records": first[name]}
                      for name, (description, steps) in SCENARIOS.items()},
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    lines = json.dumps(document, indent=1, ensure_ascii=True)
    args.output.write_text(lines + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
