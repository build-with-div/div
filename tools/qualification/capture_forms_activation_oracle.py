#!/usr/bin/env python3
"""Capture pinned Chromium 147's label activation, form submission and form
reset: which events fire, in which order, at which targets, and what the
controls hold afterwards.

The HTML Standard defines all three (the label element's activation behavior,
"Form submission", "Implicit submission" and "Resetting a form") but leaves
the label's exact behavior to the platform. This oracle records what
Chrome-for-Testing 147.0.7727.50 does. Mouse and keyboard input goes through
the DevTools protocol's `Input` domain, so Chromium handles it as real input;
the other steps are the page's own script calls.

Run it in a network namespace whose only interface is loopback, which CDP
needs, as the outer user: `unshare --user --map-root-user --net`, bring `lo`
up, then a nested `unshare --user --map-user=<uid> --map-group=<gid>`; an
outside connect must fail.

A scenario has a tree, listeners and steps, all plain data that the test
`crates/divui/tests/forms_activation_oracle.rs` builds and replays:

- A node is `[tag, id, attributes, children]`; a string child is text. Every
  element's style is absolute, so clicks need no text metrics.
- A listener is `[event type, element id, operation]`; `["prevent"]` and
  `["stop"]` act on the event, any other operation is one a step may use.
- A step is one operation. After it the capture records the events it fired
  and the page's state: the focused element, the elements that match
  `:hover`, `:active` and `:focus-visible`, and every control's live state.

A `submit` that reaches the window is cancelled there, after everything the
capture records, because the page must not navigate; a form with
`method=dialog` keeps its default action. A closing dialog's `close` event is
a task that races the frame's focus change, so it isn't recorded here;
`dialog-v1` has it. Each capture runs twice and must match.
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
FIXTURE = ROOT / "tests/fidelity/fixtures/forms-activation-v1/chromium-linux.json"


def el(tag: str, id_: str, box=None, children=(), style: str = "", **attributes) -> list:
    """An element at `box` = (left, top, width, height) of its parent.

    No margins, so that both sides click the same point of a checkbox."""
    attributes = {key.rstrip("_"): value for key, value in attributes.items()}
    if box is not None:
        left, top, width, height = box
        style = (f"position:absolute;left:{left}px;top:{top}px;"
                 f"width:{width}px;height:{height}px;margin:0;" + style)
    if style:
        attributes["style"] = style
    return [tag, id_, attributes, list(children)]


LABEL = (10, 10, 100, 60)
INNER = (10, 10, 30, 20)
CONTROL = (150, 10, 40, 20)
OTHER = (150, 50, 40, 20)
THIRD = (150, 90, 40, 20)
FOURTH = (150, 130, 40, 20)


def field_of(kind: str, id_: str, box=CONTROL) -> list:
    """A field of one input type. A color input's value is never empty."""
    value = {"value": "#000000"} if kind == "color" else {}
    return field(id_, box, kind, **value)


def label(*children, box=LABEL, id_="l", **attributes) -> list:
    return el("label", id_, box, children, **attributes)


def field(id_: str, box=CONTROL, type_="text", **attributes) -> list:
    return el("input", id_, box, type=type_, **attributes)


def form(*children, id_="f", **attributes) -> list:
    return el("form", id_, (0, 0, 380, 280), children, **attributes)


def scenario(tree, *steps, on=()) -> dict:
    return {"tree": list(tree), "listeners": [list(entry) for entry in on],
            "steps": [list(step) for step in steps]}


def interactive(node: list) -> dict:
    """Click `node` inside a label whose control is the checkbox `c`."""
    return scenario([label(node, for_="c"), field("c", type_="checkbox")], ("click", node[1]))


def target(node: list) -> dict:
    """Click a label for `node`."""
    return scenario([label(for_=node[1]), node], ("click", "l"))


ENTER = ("key", "Enter")
CLICK_L = ("click", "l")
CHECKBOX = field("c", type_="checkbox")

SCENARIOS = {
    # Labels: finding the control.
    "label_for": scenario([label(for_="c"), CHECKBOX], CLICK_L, CLICK_L),
    "label_nested": scenario(
        [label(field("c", INNER, "checkbox"), el("span", "s", (50, 10, 30, 20)))],
        ("click", "s"), ("click", "c"), ("move", "l"), CLICK_L),
    "label_for_missing": scenario([label(field("c", INNER, "checkbox"), for_="none")], CLICK_L),
    "label_for_empty": scenario([label(field("c", INNER, "checkbox"), for_="")], CLICK_L),
    "label_for_not_labelable": scenario(
        [label(field("c", INNER, "checkbox"), for_="d"), el("div", "d", CONTROL)], CLICK_L),
    "label_for_overrides_nested": scenario(
        [label(field("a", INNER, "checkbox"), for_="c"), CHECKBOX], CLICK_L, ("click", "a")),
    "label_first_descendant": scenario(
        [label(el("div", "d", INNER, [field("h", (0, 0, 5, 5), "hidden"),
                                      field("a", (5, 0, 10, 10), "checkbox")]),
               field("b", (50, 10, 20, 20), "checkbox"))], CLICK_L),
    "label_without_control": scenario([label(el("span", "s", INNER))], CLICK_L),
    "label_detached": scenario(
        [label(field("c", INNER, "checkbox"))], ("remove", "l"), ("click()", "l")),
    "label_detached_for": scenario(
        [label(for_="c"), CHECKBOX], ("remove", "l"), ("click()", "l")),
    "label_nested_labels": scenario(
        [label(label(field("b", INNER, "checkbox"), box=(40, 20, 50, 35), id_="m"), for_="c"),
         CHECKBOX], ("click", "m"), CLICK_L, ("click", "b")),
    "label_inside_control_label": scenario(
        [label(label(id_="m", box=(40, 20, 50, 35)), for_="c"), CHECKBOX], ("click", "m")),
    "label_inside_its_control": scenario(
        [form(el("button", "b", (10, 10, 120, 80), [label(for_="b")]))], CLICK_L),
    "label_nested_output": scenario(
        [label(el("output", "c", INNER, [el("span", "s", (0, 0, 10, 10))]))],
        ("click", "s"), CLICK_L),

    # Labels: the kinds of control.
    "label_radio": scenario(
        [label(for_="r"), field("r", type_="radio", name="g"),
         field("q", OTHER, "radio", name="g", checked="")], CLICK_L, CLICK_L),
    "label_text": target(field("c")),
    "label_text_focused": scenario([label(for_="c"), field("c")], ("click", "c"), CLICK_L),
    "label_moves_focus": scenario(
        [label(for_="c"), field("c"), field("d", OTHER)], ("click", "d"), CLICK_L),
    "label_readonly": target(field("c", readonly="")),
    "label_password": target(field("c", type_="password")),
    "label_textarea": target(el("textarea", "c", CONTROL)),
    "label_button": target(el("button", "c", CONTROL, type="button")),
    "label_range": target(field("c", type_="range")),
    "label_select": target(el("select", "c", CONTROL, [
        el("option", "o1", value="1"), el("option", "o2", value="2")])),
    "label_meter": target(el("meter", "c", CONTROL)),
    "label_progress": target(el("progress", "c", CONTROL)),
    "label_output": target(el("output", "c", CONTROL)),
    "label_submit": scenario(
        [form(label(for_="b"), el("button", "b", CONTROL))], CLICK_L),

    # Labels: disabled and hidden controls.
    "label_disabled_for": target(field("c", type_="checkbox", disabled="")),
    "label_disabled_nested": scenario(
        [label(field("c", INNER, "checkbox", disabled=""))], CLICK_L, ("click", "c")),
    "label_disabled_text": scenario(
        [label(for_="c"), field("c", disabled=""), field("d", OTHER)], ("click", "d"), CLICK_L),
    "label_disabled_fieldset": scenario(
        [label(for_="c"), el("fieldset", "g", (120, 0, 200, 100), [field("c", type_="checkbox")],
                             disabled="")], CLICK_L),
    "label_display_none": scenario(
        [label(for_="c"), el("input", "c", style="display:none", type="checkbox")], CLICK_L),
    "label_visibility_hidden": target(field("c", type_="checkbox", style="visibility:hidden")),

    # Labels: interactive content inside the label.
    "inside_span": interactive(el("span", "x", INNER)),
    "inside_button": interactive(el("button", "x", INNER, type="button")),
    "inside_button_child": scenario(
        [label(el("button", "x", INNER, [el("span", "s", (0, 0, 20, 10))], type="button"),
               for_="c"), CHECKBOX], ("click", "s")),
    "inside_disabled_button": interactive(el("button", "x", INNER, type="button", disabled="")),
    "inside_disabled_button_child": scenario(
        [label(el("button", "x", INNER, [el("span", "s", (0, 0, 20, 10))], type="button",
                  disabled=""), for_="c"), CHECKBOX], ("click", "s")),
    "inside_link": interactive(el("a", "x", INNER, href="#top")),
    "inside_link_without_href": interactive(el("a", "x", INNER)),
    "inside_text": interactive(field("x", INNER)),
    "inside_checkbox": interactive(field("x", INNER, "checkbox")),
    "inside_textarea": interactive(el("textarea", "x", INNER)),
    "inside_tabindex": interactive(el("span", "x", INNER, tabindex="0")),
    "inside_negative_tabindex": interactive(el("span", "x", INNER, tabindex="-1")),
    "inside_details": scenario(
        [label(el("details", "x", (10, 10, 60, 40),
                  [el("summary", "s", (0, 0, 40, 10)), el("span", "t", (0, 20, 40, 10))],
                  open=""), for_="c"), CHECKBOX], ("click", "t"), ("click", "s")),
    "inside_iframe_like_img": interactive(el("img", "x", INNER)),
    "inside_img_usemap": interactive(el("img", "x", INNER, usemap="#m")),
    "inside_meter": interactive(el("meter", "x", INNER)),
    "inside_output": interactive(el("output", "x", INNER)),

    # Labels: cancelling and stopping.
    "label_prevent_label_click": scenario(
        [label(for_="c"), CHECKBOX], CLICK_L, on=[("click", "l", ["prevent"])]),
    "label_prevent_control_click": scenario(
        [label(for_="c"), CHECKBOX], CLICK_L, on=[("click", "c", ["prevent"])]),
    "label_prevent_nested_control_click": scenario(
        [label(field("c", INNER, "checkbox"))], CLICK_L, ("click", "c"),
        on=[("click", "c", ["prevent"])]),
    "label_prevent_mousedown": scenario(
        [label(for_="c"), field("c"), field("d", OTHER)], ("click", "d"), CLICK_L,
        on=[("mousedown", "l", ["prevent"])]),
    "label_prevent_mousedown_checkbox": scenario(
        [label(for_="c"), CHECKBOX, field("d", OTHER)], ("click", "d"), CLICK_L,
        on=[("mousedown", "l", ["prevent"])]),
    "label_stop_propagation": scenario(
        [label(el("span", "s", INNER), for_="c"), CHECKBOX], ("click", "s"),
        on=[("click", "s", ["stop"])]),
    "label_listener_clicks_control": scenario(
        [label(for_="c"), CHECKBOX], CLICK_L, on=[("click", "l", ["click()", "c"])]),
    "label_listener_removes_control": scenario(
        [label(for_="c"), CHECKBOX], CLICK_L, on=[("click", "l", ["remove", "c"])]),
    "label_listener_changes_for": scenario(
        [label(for_="c"), CHECKBOX, field("d", OTHER, "checkbox")], CLICK_L,
        on=[("click", "l", ["set_attribute", "l", "for", "d"])]),
    "label_listener_disables_control": scenario(
        [label(for_="c"), CHECKBOX], CLICK_L,
        on=[("click", "l", ["set_attribute", "c", "disabled", ""])]),
    "label_control_click_removes_control": scenario(
        [label(for_="c"), CHECKBOX], CLICK_L, on=[("click", "c", ["remove", "c"])]),
    "label_control_click_moves_focus": scenario(
        [label(for_="c"), field("c"), field("d", OTHER)], CLICK_L,
        on=[("click", "c", ["focus", "d"])]),

    # Labels: how the click arrives.
    "label_script_click": scenario([label(for_="c"), CHECKBOX], ("click()", "l")),
    "label_script_click_text": scenario([label(for_="c"), field("c")], ("click()", "l")),
    "label_dispatched_click": scenario(
        [label(for_="c"), CHECKBOX], ("dispatch_click", "l")),
    "label_dispatched_click_disabled": scenario(
        [label(for_="c"), field("c", type_="checkbox", disabled="")], ("dispatch_click", "l")),
    "label_double_click": scenario([label(for_="c"), CHECKBOX], ("double_click", "l")),
    "label_double_click_text": scenario(
        [label("Accept", for_="c"), CHECKBOX], ("double_click", "l")),
    "label_triple_click": scenario([label(for_="c"), field("c")], ("triple_click", "l")),
    "label_select_text": scenario(
        [label("Accept", el("span", "s", (60, 40, 20, 10)), for_="c"), CHECKBOX],
        ("move", "l"), ("press", "l"), ("move", "s"), ("release", "s")),
    "label_click_with_shift": scenario(
        [label(for_="c"), CHECKBOX], ("click", "l", ["Shift"])),
    "label_focus_visible": scenario(
        [label(for_="c"), CHECKBOX, field("d", OTHER)], CLICK_L, ("click", "d"), CLICK_L),
    "label_press_elsewhere": scenario(
        [label(el("span", "s", INNER), for_="c"), CHECKBOX],
        ("move", "s"), ("press", "s"), ("move", "l"), ("release", "l")),
    "label_right_click": scenario([label(for_="c"), CHECKBOX], ("right_click", "l")),

    # Labels: hover and active.
    "state_for": scenario(
        [label(el("span", "s", INNER), for_="c"), CHECKBOX],
        ("move", "l"), ("press", "l"), ("release", "l"), ("move", "s"), ("press", "s"),
        ("move", "c"), ("release", "c")),
    "state_nested": scenario(
        [label(field("c", INNER, "checkbox"), el("span", "s", (50, 10, 30, 20)))],
        ("move", "s"), ("press", "s"), ("release", "s"), ("move", "c"), ("press", "c"),
        ("release", "c")),
    "state_disabled": scenario(
        [label(for_="c"), field("c", type_="checkbox", disabled="")],
        ("move", "l"), ("press", "l"), ("release", "l")),
    "state_text": scenario(
        [label(for_="c"), el("div", "p", (140, 0, 80, 60), [field("c", (10, 10, 40, 20))])],
        ("move", "l"), ("press", "l"), ("release", "l")),
    "state_interactive": scenario(
        [label(el("button", "x", INNER, type="button"), for_="c"), CHECKBOX],
        ("move", "x"), ("press", "x"), ("release", "x")),

    "state_nested_labels": scenario(
        [label(label(field("b", INNER, "checkbox"), box=(40, 20, 50, 35), id_="m"), for_="c"),
         CHECKBOX], ("move", "m"), ("press", "m"), ("release", "m"), ("move", "l")),

    # Implicit submission: Enter in a field.
    "enter_no_button": scenario([form(field("a"))], ("focus", "a"), ENTER),
    "enter_no_button_edited": scenario(
        [form(field("a"))], ("focus", "a"), ("key", "x"), ENTER, ENTER, ("blur", "a")),
    "enter_no_button_two_fields": scenario(
        [form(field("a"), field("b", OTHER))], ("focus", "a"), ("key", "x"), ENTER),
    "enter_no_button_two_with_checkbox": scenario(
        [form(field("a"), field("b", OTHER, "checkbox"), field("c", THIRD, "hidden"),
              field("d", FOURTH, "range"))], ("focus", "a"), ENTER),
    "enter_button": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "x"), ENTER),
    "enter_button_two_fields": scenario(
        [form(field("a"), field("d", THIRD), el("button", "b", OTHER))], ("focus", "a"), ENTER),
    "enter_button_disabled": scenario(
        [form(field("a"), el("button", "b", OTHER, disabled=""), el("button", "d", THIRD))],
        ("focus", "a"), ("key", "x"), ENTER),
    "enter_first_button": scenario(
        [form(el("button", "n", THIRD, type="button"), el("button", "r", FOURTH, type="reset"),
              field("a"), field("s", OTHER, "submit"), el("button", "b", (200, 50, 40, 20)))],
        ("focus", "a"), ENTER),
    "enter_image_button": scenario(
        [form(field("a"), field("s", OTHER, "image"))], ("focus", "a"), ENTER),
    "enter_button_outside_form": scenario(
        [form(field("a"), el("button", "b", OTHER)), el("button", "o", THIRD, form="f")],
        ("focus", "a"), ENTER),
    "enter_button_outside_form_first": scenario(
        [el("button", "o", THIRD, form="f"), form(field("a"), el("button", "b", OTHER))],
        ("focus", "a"), ENTER),
    "enter_field_outside_form": scenario(
        [field("a", form="f"), form(el("button", "b", OTHER))], ("focus", "a"), ENTER),
    "enter_hidden_button": scenario(
        [form(field("a"), el("button", "b", style="display:none"))], ("focus", "a"), ENTER),
    "enter_without_form": scenario([field("a")], ("focus", "a"), ("key", "x"), ENTER),
    "enter_readonly": scenario(
        [form(field("a", readonly=""), el("button", "b", OTHER))], ("focus", "a"), ENTER),
    "enter_shift": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "Enter", ["Shift"])),
    "enter_control": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"),
        ("key", "Enter", ["Control"])),
    **{f"enter_prevent_{event}": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "x"), ENTER,
        on=[(event, "b" if event == "click" else "f" if event == "submit" else "a", ["prevent"])])
       for event in ("keydown", "keypress", "beforeinput", "change", "click", "submit")},
    "enter_change_blurs": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "x"), ENTER,
        on=[("change", "a", ["blur", "a"])]),
    "enter_change_removes_field": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "x"), ENTER,
        on=[("change", "a", ["remove", "a"])]),
    "enter_change_disables_button": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "x"), ENTER,
        on=[("change", "a", ["set_attribute", "b", "disabled", ""])]),
    **{f"enter_in_{kind}": scenario(
        [form(field_of(kind, "a"), el("button", "b", OTHER))], ("focus", "a"), ENTER)
       for kind in ("checkbox", "radio", "range", "email", "number", "password", "search", "date",
                    "color", "file")},
    **{f"enter_in_{kind}_no_button": scenario(
        [form(field("a", type_=kind))], ("focus", "a"), ENTER)
       for kind in ("checkbox", "radio", "range", "number", "date", "time")},
    "enter_in_checkbox_one_field": scenario(
        [form(field("a", type_="checkbox"), field("b", OTHER))], ("focus", "a"), ENTER),
    "enter_in_image": scenario([form(field("a", type_="image"))], ("focus", "a"), ENTER),
    **{f"enter_with_{kind}_no_button": scenario(
        [form(field("a"), field_of(kind, "b", OTHER))], ("focus", "a"), ENTER)
       for kind in ("search", "tel", "url", "email", "password", "number", "date", "month",
                    "week", "time", "datetime-local", "color", "file", "radio", "bogus")},
    "enter_with_disabled_field_no_button": scenario(
        [form(field("a"), field("b", OTHER, disabled=""))], ("focus", "a"), ENTER),
    "enter_with_textarea_no_button": scenario(
        [form(field("a"), el("textarea", "b", OTHER), el("select", "s", THIRD))],
        ("focus", "a"), ENTER),
    "enter_in_textarea_with_modifiers": scenario(
        [form(el("textarea", "a", CONTROL), el("button", "b", OTHER))], ("focus", "a"),
        ("key", "Enter", ["Shift"]), ("key", "Enter", ["Control"])),
    "enter_in_textarea": scenario(
        [form(el("textarea", "a", CONTROL), el("button", "b", OTHER))], ("focus", "a"), ENTER),
    "enter_in_select": scenario(
        [form(el("select", "a", CONTROL, [el("option", "o1", value="1")]),
              el("button", "b", OTHER))], ("focus", "a"), ENTER),
    "enter_on_plain_button": scenario(
        [form(el("button", "a", CONTROL, type="button"), el("button", "b", OTHER))],
        ("focus", "a"), ENTER),
    "enter_on_second_submit": scenario(
        [form(el("button", "b", OTHER), el("button", "a", CONTROL))],
        ("focus", "a"), ENTER, ("key", " ")),
    "enter_on_reset": scenario(
        [form(field("t", THIRD, value="v"), el("button", "a", CONTROL, type="reset"))],
        ("focus", "t"), ("key", "x"), ("focus", "a"), ENTER),

    # Submitting by a click.
    "click_submit": scenario(
        [form(field("a"), el("button", "b", OTHER))], ("focus", "a"), ("key", "x"),
        ("click", "b")),
    "click_submit_input": scenario([form(field("s", OTHER, "submit"))], ("click", "s")),
    "click_image_input": scenario([form(field("s", OTHER, "image"))], ("click", "s")),
    "click_submit_child": scenario(
        [form(el("button", "b", OTHER, [el("span", "s", (0, 0, 20, 10))]))], ("click", "s")),
    "click_type_button": scenario(
        [form(el("button", "b", OTHER, type="button"), field("i", THIRD, "button"))],
        ("click", "b"), ("click", "i")),
    "click_unknown_type": scenario([form(el("button", "b", OTHER, type="bogus"))], ("click", "b")),
    "click_submit_disabled": scenario(
        [form(el("button", "b", OTHER, disabled=""))], ("click", "b"), ("click()", "b"),
        ("dispatch_click", "b")),
    "click_submit_without_form": scenario([el("button", "b", OTHER)], ("click", "b")),
    "click_submit_form_attribute": scenario(
        [form(), form(el("button", "b", OTHER, form="f"), id_="g")], ("click", "b")),
    "click_submit_prevented": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"), on=[("click", "b", ["prevent"])]),
    "click_submit_prevented_on_form": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"), on=[("click", "f", ["prevent"])]),
    "click_submit_stopped": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"), on=[("click", "b", ["stop"])]),
    "click_submit_script": scenario(
        [form(el("button", "b", OTHER))], ("click()", "b"), ("dispatch_click", "b")),
    "click_submit_removes_form": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"), on=[("click", "b", ["remove", "f"])]),
    "click_submit_removes_button": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"), on=[("click", "b", ["remove", "b"])]),
    "click_submit_disables_button": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"),
        on=[("click", "b", ["set_attribute", "b", "disabled", ""])]),
    "click_submit_changes_type": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"),
        on=[("click", "b", ["set_attribute", "b", "type", "button"])]),
    "click_submit_requests_submit": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"),
        on=[("click", "b", ["request_submit", "f", None])]),
    "submit_requests_submit": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"),
        on=[("submit", "f", ["request_submit", "f", None])]),
    "submit_clicks_submit": scenario(
        [form(el("button", "b", OTHER))], ("click", "b"),
        on=[("submit", "f", ["click()", "b"])]),
    "submit_resets": scenario(
        [form(field("a", value="v"), el("button", "b", OTHER))], ("set_value", "a", "w"),
        ("click", "b"), on=[("submit", "f", ["reset", "f"])]),
    "click_detached_submit": scenario(
        [form(el("button", "b", OTHER))], ("remove", "f"), ("click()", "b")),

    # requestSubmit().
    "request_submit": scenario([form(el("button", "b", OTHER))], ("request_submit", "f", None)),
    "request_submit_submitter": scenario(
        [form(el("button", "b", OTHER), el("button", "d", THIRD))], ("request_submit", "f", "d")),
    "request_submit_input": scenario(
        [form(field("s", OTHER, "submit"))], ("request_submit", "f", "s")),
    "request_submit_foreign": scenario(
        [form(), form(el("button", "b", OTHER), id_="g")], ("request_submit", "f", "b")),
    "request_submit_unowned": scenario(
        [form(), el("button", "b", OTHER)], ("request_submit", "f", "b")),
    "request_submit_not_submit_button": scenario(
        [form(el("button", "b", OTHER, type="button"), field("a"), el("span", "s", THIRD))],
        ("request_submit", "f", "b"), ("request_submit", "f", "a"), ("request_submit", "f", "s")),
    "request_submit_disabled": scenario(
        [form(el("button", "b", OTHER, disabled=""))], ("request_submit", "f", "b")),
    "request_submit_detached": scenario(
        [form(el("button", "b", OTHER))], ("remove", "f"), ("request_submit", "f", None),
        ("request_submit", "f", "b")),

    # Resetting.
    "reset_values": scenario(
        [form(field("t", value="one"), field("e", OTHER),
              field("c", THIRD, "checkbox", checked=""), field("d", FOURTH, "checkbox"),
              field("p", (200, 10, 20, 20), "radio", name="g", checked=""),
              field("q", (200, 50, 20, 20), "radio", name="g"),
              field("n", (200, 90, 40, 20), "range", value="20"),
              field("m", (200, 130, 40, 20), "range"),
              field("h", (0, 0, 1, 1), "hidden", value="kept"),
              el("button", "r", (10, 200, 40, 20), type="reset", value="r"))],
        ("set_value", "t", "two"), ("set_value", "e", "three"), ("click", "c"), ("click", "d"),
        ("set_indeterminate", "d", True), ("click", "q"), ("set_value", "n", "70"),
        ("set_value", "m", "10"), ("set_value", "h", "changed"), ("click", "r")),
    "reset_types": scenario(
        [form(field("a", type_="number", value="5"), field("b", OTHER, "password", value="p"),
              field("c", THIRD, "date", value="2026-01-02"), field("d", FOURTH, "color",
                                                                   value="#ff0000"))],
        ("set_value", "a", "6"), ("set_value", "b", "q"), ("set_value", "c", "2026-03-04"),
        ("set_value", "d", "#00ff00"), ("reset", "f")),
    "reset_radio_defaults": scenario(
        [form(field("p", type_="radio", name="g"), field("q", OTHER, "radio", name="g", checked=""),
              field("r", THIRD, "radio", name="g", checked=""))],
        ("click", "p"), ("reset", "f"), ("click", "q"), ("reset", "f")),
    "reset_same_default": scenario(
        [form(field("t", value="one"))], ("set_value", "t", "two"),
        ("set_attribute", "t", "value", "two"), ("set_value", "t", "three"), ("reset", "f")),
    "reset_edited": scenario(
        [form(field("t", value="one"), el("button", "r", OTHER, type="reset"))],
        ("focus", "t"), ("key", "x"), ("reset", "f"), ("blur", "t"),
        ("focus", "t"), ("key", "y"), ("click", "r")),
    "reset_after_attribute": scenario(
        [form(field("t", value="one"), CHECKBOX)],
        ("set_value", "t", "two"), ("click", "c"), ("set_attribute", "t", "value", "three"),
        ("set_attribute", "c", "checked", ""), ("reset", "f"),
        ("remove_attribute", "t", "value"), ("remove_attribute", "c", "checked"), ("reset", "f")),
    "reset_makes_clean": scenario(
        [form(CHECKBOX)], ("click", "c"), ("reset", "f"), ("set_attribute", "c", "checked", "")),
    "reset_select": scenario(
        [form(el("select", "s", CONTROL, [
            el("option", "o1", value="1"), el("option", "o2", value="2", selected=""),
            el("option", "o3", value="3")]))],
        ("set_value", "s", "3"), ("reset", "f")),
    "reset_select_without_default": scenario(
        [form(el("select", "s", CONTROL, [
            el("option", "o1", value="1", disabled=""), el("option", "o2", value="2"),
            el("option", "o3", value="3")]))],
        ("set_value", "s", "3"), ("reset", "f")),
    "reset_disabled_and_outside": scenario(
        [form(field("a", value="one", disabled="")), field("b", OTHER, form="f", value="two"),
         field("d", THIRD, value="three")],
        ("set_value", "a", "x"), ("set_value", "b", "x"), ("set_value", "d", "x"), ("reset", "f")),
    "reset_prevented": scenario(
        [form(field("a", value="one"), el("button", "r", OTHER, type="reset"))],
        ("set_value", "a", "x"), ("click", "r"), ("reset", "f"),
        on=[("reset", "f", ["prevent"])]),
    "reset_click_prevented": scenario(
        [form(field("a", value="one"), el("button", "r", OTHER, type="reset"))],
        ("set_value", "a", "x"), ("click", "r"), on=[("click", "r", ["prevent"])]),
    "reset_reentrant": scenario(
        [form(field("a", value="one"))], ("set_value", "a", "x"), ("reset", "f"),
        on=[("reset", "f", ["reset", "f"])]),
    "reset_disabled_button": scenario(
        [form(el("button", "r", OTHER, type="reset", disabled=""))], ("click", "r"),
        ("click()", "r")),
    "reset_input_and_child": scenario(
        [form(field("i", OTHER, "reset"),
              el("button", "r", THIRD, [el("span", "s", (0, 0, 20, 10))], type="reset"))],
        ("click", "i"), ("click", "s")),
    "reset_removed_form": scenario(
        [form(field("a", value="one"), el("button", "r", OTHER, type="reset"))],
        ("set_value", "a", "x"), ("click", "r"), on=[("click", "r", ["remove", "f"])]),
    "reset_detached": scenario(
        [form(field("a", value="one"), el("button", "r", OTHER, type="reset"))],
        ("remove", "f"), ("set_value", "a", "x"), ("click()", "r"),
        ("set_value", "a", "x"), ("reset", "f")),
    "reset_without_form": scenario([el("button", "r", OTHER, type="reset")], ("click", "r")),

    # method=dialog: the submission that closes a dialog.
    "dialog_submit": scenario(
        [el("dialog", "d", (0, 0, 300, 200),
            [form(el("button", "b", OTHER, value="yes"), method="dialog")])],
        ("show_modal", "d"), ("click", "b")),
    "dialog_submit_without_value": scenario(
        [el("dialog", "d", (0, 0, 300, 200),
            [form(field("a"), el("button", "b", OTHER), method="DIALOG")])],
        ("show_modal", "d"), ("focus", "a"), ENTER),
    "dialog_request_submit": scenario(
        [el("dialog", "d", (0, 0, 300, 200), [form(method="dialog")])],
        ("show", "d"), ("request_submit", "f", None)),
    "dialog_submit_prevented": scenario(
        [el("dialog", "d", (0, 0, 300, 200),
            [form(el("button", "b", OTHER, value="yes"), method="dialog")])],
        ("show_modal", "d"), ("click", "b"), on=[("submit", "f", ["prevent"])]),
    "dialog_formmethod": scenario(
        [el("dialog", "d", (0, 0, 300, 200),
            [form(el("button", "b", OTHER, value="yes", formmethod="dialog"),
                  el("button", "p", THIRD, value="no", formmethod="post"), method="dialog")])],
        ("show_modal", "d"), ("click", "p"), ("click", "b")),
    "dialog_formmethod_only": scenario(
        [el("dialog", "d", (0, 0, 300, 200),
            [form(el("button", "b", OTHER, value="yes", formmethod="dialog"))])],
        ("show_modal", "d"), ("click", "b")),
    "dialog_submit_outside_dialog": scenario(
        [form(el("button", "b", OTHER, value="yes"), method="dialog"),
         el("dialog", "d", (0, 0, 300, 200))],
        ("show", "d"), ("click()", "b")),
    "dialog_submit_closed": scenario(
        [el("dialog", "d", (0, 0, 300, 200),
            [form(el("button", "b", OTHER, value="yes"), method="dialog")])], ("click()", "b")),
}

# Runs in the page. `div.run` performs one operation and `div.take` returns
# what it recorded since the last call.
SCRIPT = """
((scenario) => {
  const byId = {};
  const build = ([tag, id, attributes, children]) => {
    const e = document.createElement(tag);
    byId[id] = e;
    e.id = id;
    for (const [name, value] of Object.entries(attributes)) e.setAttribute(name, value);
    e.append(...children.map(c => typeof c === "string" ? c : build(c)));
    return e;
  };
  document.body.style.margin = "0";
  document.body.append(...scenario.tree.map(build));
  const elements = Object.values(byId);
  let events = [];
  const types = ["mousedown", "mouseup", "click", "dblclick", "auxclick", "keydown", "keypress",
    "keyup", "focus", "blur", "focusin", "focusout", "beforeinput", "input", "change", "submit",
    "reset"];
  // Every element records its own events, so detached trees record too.
  for (const type of types) for (const e of elements) {
    e.addEventListener(type, event => {
      if (event.target !== e) return;
      const record = [type, e.id];
      if (["mousedown", "mouseup", "click", "dblclick", "auxclick"].includes(type))
        record.push({detail: event.detail, button: event.button, x: event.clientX,
                     y: event.clientY, shift: event.shiftKey});
      if (type === "click")
        Object.assign(record[2], {
          offset: [event.offsetX, event.offsetY], buttons: event.buttons,
          pointer: [event.pointerId, event.pointerType, event.isPrimary, event.pressure]});
      if (type === "submit")
        record.push({submitter: event.submitter && event.submitter.id});
      if (["submit", "reset", "click"].includes(type))
        Object.assign(record[2] ?? (record[2] = {}),
                      {bubbles: event.bubbles, cancelable: event.cancelable});
      events.push(record);
    }, true);
  }
  const operations = {
    "click()": id => byId[id].click(),
    dispatch_click: id => byId[id].dispatchEvent(
      new MouseEvent("click", {bubbles: true, cancelable: true, composed: true})),
    focus: id => byId[id].focus(),
    blur: id => byId[id].blur(),
    remove: id => byId[id].remove(),
    request_submit: (id, submitter) =>
      submitter === null ? byId[id].requestSubmit() : byId[id].requestSubmit(byId[submitter]),
    reset: id => byId[id].reset(),
    show: id => byId[id].show(),
    show_modal: id => byId[id].showModal(),
    set_value: (id, value) => { byId[id].value = value; },
    set_indeterminate: (id, value) => { byId[id].indeterminate = value; },
    set_attribute: (id, name, value) => byId[id].setAttribute(name, value),
    remove_attribute: (id, name) => byId[id].removeAttribute(name),
  };
  for (const [type, id, [operation, ...args]] of scenario.listeners) {
    byId[id].addEventListener(type, event => {
      if (operation === "prevent") event.preventDefault();
      else if (operation === "stop") event.stopPropagation();
      else operations[operation](...args);
    });
  }
  // The page must not navigate; a dialog submission does not.
  addEventListener("submit", event => {
    const method = event.submitter && event.submitter.hasAttribute("formmethod")
      ? event.submitter.formMethod : event.target.method;
    if (method !== "dialog") event.preventDefault();
  });
  const control = e => {
    if (e.localName === "input" && ["checkbox", "radio"].includes(e.type))
      return e.indeterminate ? {checked: e.checked, indeterminate: true} : {checked: e.checked};
    if (["input", "textarea", "select"].includes(e.localName)) return {value: e.value};
    if (e.localName === "dialog") return {open: e.open, returnValue: e.returnValue};
    if (e.localName === "details") return {open: e.open};
    return null;
  };
  window.div = {
    run: ([operation, ...args]) => {
      try { operations[operation](...args); return null; } catch (error) { return error.name; }
    },
    point: id => { const r = byId[id].getBoundingClientRect(); return [r.x + 3, r.y + 3]; },
    take: () => {
      const taken = events;
      events = [];
      const matching = s => elements.filter(e => e.isConnected && e.matches(s)).map(e => e.id);
      return {
        events: taken,
        focus: document.activeElement === document.body ? null : document.activeElement.id,
        focus_visible: matching(":focus-visible"),
        hover: matching(":hover"),
        active: matching(":active"),
        controls: Object.fromEntries(
          elements.map(e => [e.id, control(e)]).filter(([, state]) => state)),
      };
    },
  };
})(SCENARIO)
"""

FRAMES = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r))))"

MODIFIERS = {"Alt": 1, "Control": 2, "Meta": 4, "Shift": 8}
KEYS = {"Enter": ("Enter", 13, "\r"), " ": ("Space", 32, " ")}


class Page:
    """One loaded scenario and the input it receives."""

    def __init__(self, browser):
        self.browser = browser
        self.buttons = 0

    def mouse(self, kind: str, x: float, y: float, button="none", count=0, modifiers=0) -> None:
        self.browser.client.command("Input.dispatchMouseEvent", {
            "type": kind, "x": x, "y": y, "button": button, "buttons": self.buttons,
            "clickCount": count, "modifiers": modifiers,
        })

    def step(self, step: list) -> str | None:
        operation, *args = step
        if operation == "key":
            name, *rest = args
            modifiers = sum(MODIFIERS[m] for m in (rest[0] if rest else []))
            code, virtual, text = KEYS.get(name) or (f"Key{name.upper()}", ord(name.upper()), name)
            key = {"key": name, "code": code, "windowsVirtualKeyCode": virtual,
                   "nativeVirtualKeyCode": virtual, "modifiers": modifiers}
            self.browser.client.command("Input.dispatchKeyEvent",
                                        {"type": "keyDown", "text": text, **key})
            self.browser.client.command("Input.dispatchKeyEvent", {"type": "keyUp", **key})
            return None
        presses = {"click": 1, "right_click": 1, "double_click": 2, "triple_click": 3}
        if operation not in ("move", "press", "release", *presses):
            return self.browser.evaluate(f"div.run({json.dumps(step)})")
        x, y = self.browser.evaluate(f"div.point({json.dumps(args[0])})")
        modifiers = sum(MODIFIERS[m] for m in (args[1] if len(args) > 1 else []))
        if operation == "move" or operation in presses:
            self.mouse("mouseMoved", x, y, "left" if self.buttons else "none",
                       modifiers=modifiers)
        button, bit = ("right", 2) if operation == "right_click" else ("left", 1)
        for count in range(1, presses.get(operation, 1) + 1):
            if operation != "move" and operation != "release":
                self.buttons = bit
                self.mouse("mousePressed", x, y, button, count, modifiers)
            if operation != "move" and operation != "press":
                self.buttons = 0
                self.mouse("mouseReleased", x, y, button, count, modifiers)
        return None


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "forms.html"
    page.write_text("<!DOCTYPE html><html><head></head><body></body></html>", encoding="utf-8")
    records = {}
    with offsets.LinuxChrome(chrome) as browser:
        # Without it a page that got no mouse press fires no focus events.
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, spec in SCENARIOS.items():
            browser.load(page)
            browser.evaluate(SCRIPT.replace("SCENARIO", json.dumps(spec)))
            browser.evaluate(FRAMES, await_promise=True)
            state = Page(browser)
            records[name] = []
            for step in spec["steps"]:
                error = state.step(step)
                browser.evaluate(FRAMES, await_promise=True)
                record = browser.evaluate("div.take()")
                if error is not None:
                    record["error"] = error
                records[name].append(record)
            # End a press the scenario left open, and move the pointer out.
            if state.buttons:
                raise RuntimeError(f"{name} leaves a button pressed")
            state.mouse("mouseMoved", offsets.WIDTH - 1, offsets.HEIGHT - 1)
    return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-forms-activation-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        differing = [name for name in first if first[name] != second[name]]
        raise RuntimeError(f"the two captures differ in {differing}")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, mouse and keyboard through the Input domain, no network",
        "viewport": [offsets.WIDTH, offsets.HEIGHT],
        "scenarios": {name: {**SCENARIOS[name], "records": first[name]} for name in SCENARIOS},
    }
    lines = ["{"]
    for key in ("chromium", "platform", "method", "viewport"):
        lines.append(f" {json.dumps(key)}: {json.dumps(document[key])},")
    lines.append(' "scenarios": {')
    names = list(document["scenarios"])
    for name in names:
        spec = document["scenarios"][name]
        comma = "" if name == names[-1] else ","
        lines.append(f"  {json.dumps(name)}: {{")
        for key in ("tree", "listeners", "steps"):
            lines.append(f"   {json.dumps(key)}: {json.dumps(spec[key])},")
        lines.append('   "records": [')
        for index, record in enumerate(spec["records"]):
            end = "" if index == len(spec["records"]) - 1 else ","
            lines.append(f"    {json.dumps(record)}{end}")
        lines.append(f"   ]\n  }}{comma}")
    lines.append(" }\n}")
    text = "\n".join(lines) + "\n"
    if json.loads(text) != json.loads(json.dumps(document)):
        raise RuntimeError("the compact layout lost data")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
