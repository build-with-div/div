#!/usr/bin/env python3
"""Capture pinned Chromium 147's form entry lists and constraint validation:
what `new FormData(form, submitter)` holds, which validity flags and message
each control has, and which events a submission of the form fires.

The HTML Standard defines the entry list ("Constructing the entry list") and
the flags ("Constraint validation"), but leaves the messages and what
"report the problems to the user" does to the browser.

Run it as the other loopback captures, `capture_forms_activation_oracle.py`
among them: in a network namespace whose only interface is loopback.

A scenario is a tree inside one form, steps and an optional submitter, all
plain data that `crates/divui/tests/form_data_oracle.rs` builds and replays:

- A node is `[tag, id, attributes, children]`; a string child is text.
- A step sets a control's state before the record: `["value", id, text]`,
  `["checked", id, bool]`, `["custom", id, message]` through the DOM, and
  `["type", id, text]` as keyboard input that replaces the control's text, and
  `["backspace", id, ""]` as that key at the end of it.

The record holds the entry list, every control's flags, `willValidate` and
`validationMessage`, the form's `checkValidity()` with the `invalid` events it
fired, and then the events and the focused element of a submission: a click on
the submitter, or `requestSubmit()` without one. Each capture runs twice and
must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/form-data-v1/chromium-linux.json"


def el(tag: str, id_: str, *children, **attributes) -> list:
    return [tag, id_, {key.strip("_").replace("_", "-"): value
                       for key, value in attributes.items()}, list(children)]


def field(type_: str, id_="a", **attributes) -> list:
    return el("input", id_, type=type_, **{"name": id_, **attributes})


def option(id_: str, text: str, **attributes) -> list:
    return el("option", id_, text, **attributes)


SUBMIT = el("button", "s", "Send", name="s", value="go")


def scenario(tree, *steps, submitter=None, **form) -> dict:
    return {"form": form, "tree": list(tree), "steps": [list(step) for step in steps],
            "submitter": submitter}


def one(type_: str, value: str | None = None, **attributes) -> dict:
    """One input of `type_`, its value set through the DOM."""
    steps = [] if value is None else [("value", "a", value)]
    return scenario([field(type_, **attributes), SUBMIT], *steps, submitter="s")


SCENARIOS = {
    # Entry lists.
    "entries_text": scenario([
        field("text", "a", value="one"), field("hidden", "b", value="two"),
        el("textarea", "c", "three", name="c"), field("password", "d"),
        el("input", "nameless", type="text", value="x"),
        el("input", "emptyname", type="text", name="", value="x"), SUBMIT]),
    "entries_order_and_repeats": scenario([
        field("text", "x", name="k", value="1"),
        el("div", "w", field("text", "y", name="k", value="2")),
        field("text", "z", name="k", value="3")]),
    "entries_checkables": scenario([
        field("checkbox", "a"), field("checkbox", "b", checked=""),
        field("checkbox", "c", value="yes", checked=""),
        field("radio", "r1", name="r", value="1"),
        field("radio", "r2", name="r", value="2", checked=""),
        field("radio", "r3", name="q"), field("checkbox", "e", value="", checked="")]),
    "entries_disabled": scenario([
        field("text", "a", value="1", disabled=""),
        el("fieldset", "fs", field("text", "b", value="2"), disabled=""),
        field("text", "c", value="3", readonly=""),
        el("datalist", "dl", field("text", "d", value="4"))]),
    "entries_select": scenario([
        el("select", "a", option("a1", "One", value="1"), option("a2", "Two", value="2"), name="a"),
        el("select", "b", option("b1", " Text  value "), name="b"),
        el("select", "c", option("c1", "One", value="1", selected="", disabled=""),
           option("c2", "Two", value="2"), name="c"),
        el("select", "d", option("d1", "1", selected=""), option("d2", "2"),
           el("optgroup", "og", option("d3", "3", selected="")), name="d", multiple=""),
        el("select", "e", name="e")]),
    "entries_submitter": scenario([
        field("submit", "o", value="other"), SUBMIT, field("text", "a", value="1")], submitter="s"),
    "entries_submitter_first": scenario([SUBMIT, field("text", "a", value="1")], submitter="s"),
    "entries_submit_input": scenario([field("submit", "o")], submitter="o"),
    "entries_submit_button_without_value": scenario([el("button", "o", "Go", name="o")],
                                                    submitter="o"),
    "entries_other_inputs": scenario([
        field("range", "a"), field("color", "b"), field("button", "c", value="x"),
        field("reset", "d", value="x"), field("number", "e", value="4"),
        field("date", "f", value="2026-12-25"), field("search", "g", value="q")]),
    "entries_form_attribute": scenario([
        el("form", "inner"), field("text", "a", value="1", form="missing"),
        field("text", "b", value="1", form="f")]),
    "entries_charset": scenario([field("hidden", "a", name="_charset_"),
                                 field("text", "b", name="_charset_")]),
    "entries_textarea_newlines": scenario([el("textarea", "a", name="a")],
                                          ("value", "a", "x\r\ny\nz")),
    "entries_sanitized": scenario([
        field("email", "a"), field("url", "b"), field("number", "c"), field("text", "d")],
        ("value", "a", " me@div.build "), ("value", "b", " https://div.build "),
        ("value", "d", " a ")),
    # Required.
    "required_empty": one("text", required=""),
    "required_space": one("text", " ", required=""),
    "required_filled": one("text", "x", required=""),
    "required_password": one("password", required=""),
    "required_email": one("email", required=""),
    "required_number": one("number", required=""),
    "required_date": one("date", required=""),
    "required_checkbox": one("checkbox", required=""),
    "required_checkbox_checked": one("checkbox", required="", checked=""),
    "required_file": one("file", required=""),
    "required_range": one("range", required=""),
    "required_hidden": one("hidden", required=""),
    "required_readonly": one("text", required="", readonly=""),
    "required_disabled": one("text", required="", disabled=""),
    "required_textarea": scenario([el("textarea", "a", name="a", required=""), SUBMIT],
                                  submitter="s"),
    "required_radio": scenario([
        field("radio", "a", name="r", value="1", required=""),
        field("radio", "b", name="r", value="2"), field("radio", "c", name="q"), SUBMIT],
        submitter="s"),
    "required_radio_checked": scenario([
        field("radio", "a", name="r", value="1", required=""),
        field("radio", "b", name="r", value="2"), SUBMIT], ("checked", "b", True), submitter="s"),
    "required_select_placeholder": scenario([
        el("select", "a", option("a1", "Choose", value=""), option("a2", "Two", value="2"),
           name="a", required=""), SUBMIT], submitter="s"),
    "required_select_chosen": scenario([
        el("select", "a", option("a1", "Choose", value=""),
           option("a2", "Two", value="2", selected=""), name="a", required=""), SUBMIT],
        submitter="s"),
    "required_select_empty_second": scenario([
        el("select", "a", option("a1", "One", value="1"),
           option("a2", "None", value="", selected=""), name="a", required=""), SUBMIT],
        submitter="s"),
    "required_select_none": scenario([
        el("select", "a", name="a", required=""), SUBMIT], submitter="s"),
    # Types.
    "email_empty": one("email"),
    "email_good": one("email", "a.b+c@div.build"),
    "email_local_host": one("email", "me@localhost"),
    "email_no_at": one("email", "me"),
    "email_no_local": one("email", "@div.build"),
    "email_no_domain": one("email", "me@"),
    "email_space": one("email", "m e@div.build"),
    "email_domain_space": one("email", "me@div build"),
    "email_two_ats": one("email", "me@div@build"),
    "email_dots": one("email", "me@div..build"),
    "email_dot_end": one("email", "me@div."),
    "email_dot_start": one("email", "me@.div"),
    "email_domain_symbol": one("email", "me@di_v.build"),
    "email_local_symbol": one("email", "m(e@div.build"),
    "email_dash_end": one("email", "me@div-.build"),
    "email_multiple_good": one("email", "a@b.c, d@e.f", multiple=""),
    "email_multiple_bad": one("email", "a@b.c, d", multiple=""),
    "email_multiple_empty": one("email", "a@b.c,", multiple=""),
    "url_good": one("url", "https://div.build/a?b#c"),
    "url_mailto": one("url", "mailto:me@div.build"),
    "url_relative": one("url", "div.build"),
    "url_no_host": one("url", "https://"),
    "url_space_host": one("url", "https://a b/"),
    "url_bad_port": one("url", "https://div.build:99999/"),
    # Lengths apply to what the user typed.
    "minlength_script": one("text", "ab", minlength="4"),
    "minlength_typed": scenario([field("text", minlength="4"), SUBMIT], ("type", "a", "ab"),
                                submitter="s"),
    "minlength_typed_one": scenario([field("password", minlength="8"), SUBMIT], ("type", "a", "a"),
                                    submitter="s"),
    "minlength_typed_enough": scenario([field("text", minlength="4"), SUBMIT],
                                       ("type", "a", "abcd"), submitter="s"),
    "minlength_typed_emoji": scenario([field("text", minlength="4"), SUBMIT],
                                      ("type", "a", "\U0001f600a"), submitter="s"),
    "minlength_then_script": scenario([field("text", minlength="4"), SUBMIT], ("type", "a", "ab"),
                                      ("value", "a", "abc"), submitter="s"),
    "minlength_textarea": scenario([el("textarea", "a", name="a", minlength="4"), SUBMIT],
                                   ("type", "a", "ab"), submitter="s"),
    "maxlength_script": one("text", "abcdef", maxlength="4"),
    "maxlength_default": one("text", None, minlength="2", maxlength="4"),
    "maxlength_edited": scenario([
        el("input", "a", type="text", name="a", value="abcdefg", maxlength="4"), SUBMIT],
        ("backspace", "a", ""), submitter="s"),
    "number_bad_input": scenario([field("number"), SUBMIT], ("type", "a", "-"), submitter="s"),
    "number_bad_input_required": scenario([field("number", required=""), SUBMIT],
                                          ("type", "a", "-"), submitter="s"),
    # Numbers and dates.
    "number_min": one("number", "4", min="5"),
    "number_max": one("number", "11", max="10"),
    "number_inside": one("number", "7", min="5", max="10"),
    "number_step": one("number", "1.5"),
    "number_step_base": one("number", "4", min="1", step="2"),
    "number_step_decimal": one("number", "0.3", step="0.1"),
    "number_step_any": one("number", "1.5", step="any"),
    "number_step_last": one("number", "10", min="0", max="11", step="4"),
    "number_step_value_base": scenario([field("number", value="1.5"), SUBMIT], submitter="s"),
    "range_clamped": one("range", "200", min="0", max="100"),
    "date_min": one("date", "2026-12-24", min="2026-12-25"),
    "date_max": one("date", "2026-12-26", max="2026-12-25"),
    "date_step": one("date", "2026-12-26", min="2026-12-24", step="7"),
    "time_max": one("time", "18:30", max="17:00"),
    "month_min": one("month", "2026-01", min="2026-02"),
    "week_min": one("week", "2026-W01", min="2026-W02"),
    "datetime_min": one("datetime-local", "2026-12-24T10:00", min="2026-12-24T11:00"),
    # Custom messages and who is a candidate.
    "custom": scenario([field("text", "a", value="x"), SUBMIT], ("custom", "a", "Taken"),
                       submitter="s"),
    "custom_and_required": scenario([field("text", "a", required=""), SUBMIT],
                                    ("custom", "a", "Taken"), submitter="s"),
    "custom_cleared": scenario([field("text", "a", value="x"), SUBMIT], ("custom", "a", "Taken"),
                               ("custom", "a", ""), submitter="s"),
    "custom_disabled": scenario([field("text", "a", disabled=""), SUBMIT],
                                ("custom", "a", "Taken"), submitter="s"),
    "custom_submit_button": scenario([SUBMIT], ("custom", "s", "No"), submitter="s"),
    "custom_plain_button": scenario([el("button", "a", "x", type="button"), SUBMIT],
                                    ("custom", "a", "No"), submitter="s"),
    "title_with_required": one("text", required="", title="Your name"),
    # Submission.
    "submit_two_invalid": scenario([
        field("text", "a", required=""), field("text", "b", value="x"),
        field("email", "c", value="me"), SUBMIT], submitter="s"),
    "submit_without_submitter": scenario([field("text", "a", required="")]),
    "submit_novalidate": scenario([field("text", "a", required=""), SUBMIT], submitter="s",
                                  novalidate=""),
    "submit_formnovalidate": scenario([
        field("text", "a", required=""), el("button", "o", "Save", formnovalidate="")],
        submitter="o"),
    "submit_first_not_focusable": scenario([
        field("text", "a", required="", style="display:none"),
        field("text", "b", required=""), SUBMIT], submitter="s"),
    "submit_transparent_checkbox": scenario([
        field("checkbox", "a", required="", tabindex="-1",
              style="position:absolute;opacity:0;pointer-events:none"), SUBMIT], submitter="s"),
}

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
  const form = build(["form", "f", scenario.form, scenario.tree]);
  document.body.append(form);
  const events = [];
  for (const type of ["invalid", "focus", "submit"]) {
    addEventListener(type, e => {
      if (!e.target.id) return;
      if (type === "submit") e.preventDefault();
      events.push(type === "invalid" ? [type, e.target.id, e.bubbles, e.cancelable]
                                     : [type, e.target.id]);
    }, true);
  }
  const take = () => events.splice(0);
  const submitter = scenario.submitter ? byId[scenario.submitter] : null;
  window.div = {
    set([operation, id, value]) {
      const e = byId[id];
      if (operation === "value") e.value = value;
      else if (operation === "checked") e.checked = value;
      else if (operation === "custom") e.setCustomValidity(value);
      else if (operation === "type") { e.focus(); e.select(); }
      else { e.focus(); e.setSelectionRange(e.value.length, e.value.length); }
    },
    record() {
      const record = {};
      document.activeElement.blur();
      take();
      record.entries = [...new FormData(form, submitter)].map(([name, value]) =>
        typeof value === "string" ? [name, value] : [name, {file: value.name}]);
      record.controls = {};
      for (const [id, e] of Object.entries(byId)) {
        if (!("validity" in e) || e.tagName === "FIELDSET") continue;
        const flags = [];
        for (const flag in e.validity) if (flag !== "valid" && e.validity[flag]) flags.push(flag);
        if (e.validity.valid !== (flags.length === 0)) throw new Error("valid disagrees");
        record.controls[id] = {willValidate: e.willValidate, flags, message: e.validationMessage};
      }
      record.checkValidity = form.checkValidity();
      record.checkEvents = take();
      if (submitter) submitter.click(); else form.requestSubmit();
      return record;
    },
    finish: () => [take(), document.activeElement.id],
  };
})(SCENARIO)
"""
FRAMES = "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r))))"


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "form-data.html"
    page.write_text("<!DOCTYPE html><html><head></head><body></body></html>", encoding="utf-8")
    records = {}
    with offsets.LinuxChrome(chrome) as browser:
        browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
        for name, spec in SCENARIOS.items():
            browser.load(page)
            browser.evaluate(SCRIPT.replace("SCENARIO", json.dumps(spec)))
            for step in spec["steps"]:
                browser.evaluate(f"div.set({json.dumps(step)})")
                if step[0] == "type":
                    browser.client.command("Input.insertText", {"text": step[2]})
                elif step[0] == "backspace":
                    for kind in ("rawKeyDown", "keyUp"):
                        browser.client.command("Input.dispatchKeyEvent", {
                            "type": kind, "key": "Backspace", "code": "Backspace",
                            "windowsVirtualKeyCode": 8})
            browser.evaluate(FRAMES, await_promise=True)
            record = browser.evaluate("div.record()")
            browser.evaluate(FRAMES, await_promise=True)
            record["submitEvents"], record["focused"] = browser.evaluate("div.finish()")
            records[name] = record
    return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-form-data-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        differing = [name for name in first if first[name] != second[name]]
        raise RuntimeError(f"the two captures differ in {differing}")
    lines = ["{", f' "chromium": {json.dumps(offsets.CHROMIUM_VERSION)},', ' "platform": "linux",',
             ' "scenarios": {']
    names = list(SCENARIOS)
    for name in names:
        comma = "" if name == names[-1] else ","
        lines.append(f"  {json.dumps(name)}: {{")
        lines.append(f'   "scenario": {json.dumps(SCENARIOS[name])},')
        lines.append(f'   "record": {json.dumps(first[name])}')
        lines.append(f"  }}{comma}")
    text = "\n".join(lines + [" }", "}"]) + "\n"
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
