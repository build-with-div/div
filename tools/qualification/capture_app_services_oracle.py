#!/usr/bin/env python3
"""Capture pinned Chromium 147 for the application services of Div: the name
of the system's time zone, what a page sees when its window loses and regains
focus, and the text of an element's inline style.

- `time-zone-linux.json`: `Intl.DateTimeFormat().resolvedOptions().timeZone`
  in a browser started with each value of `TZ`.
- `window-focus-linux.json`: the events a page gets, with
  `document.hasFocus()`, `document.activeElement` and the elements matching
  `:focus`, `:focus-visible`, `:focus-within` and `:active`, when the window
  is deactivated and activated again: with a text field focused, with nothing
  focused, with the mouse button held on a button, with a key held, and with
  an uncommitted composition. Minimizing the browser's window takes the focus
  away and restoring it gives it back. That also fires `visibilitychange`,
  which a window that only loses the focus does not get, so the capture
  leaves that event out.
- `window-open-linux.json`: the same record for a page in a second window that
  opens behind the first one, visible but not active, until it is brought to
  the front or gets a mouse press. The page's head installs the listeners, so
  the first record has every event since the page began to load.
- `inline-style-linux.json`: `cssText`, `getPropertyValue` and the `style`
  attribute after sequences of `setProperty`, `removeProperty` and `cssText`.

Run it in a network namespace whose only interface is loopback, which CDP
needs: `unshare --user --map-root-user --net`, then bring `lo` up. Each part
runs twice and must match. `crates/div-platform/src/time_zone.rs` and
`crates/divui/tests/window_focus.rs` read the JSON.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import sys
import tempfile
import time
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/app-services-v1"

TIME_ZONES = [
    "Europe/Stockholm", "America/New_York", "Asia/Kolkata", "Asia/Calcutta",
    "America/Argentina/Buenos_Aires", "Etc/GMT+5", "UTC", "GMT", "",
    ":Europe/Paris", "EST5EDT", "/usr/share/zoneinfo/Europe/Paris",
    ":/usr/share/zoneinfo/posix/Asia/Tokyo", "Nonsense/Zone", "CET-1CEST",
]

PAGE = """<!DOCTYPE html><html><head><style>
body { margin: 0 }
#field, #push { position: absolute; left: 10px; width: 100px; height: 20px; margin: 0; padding: 0; border: 0 }
#field { top: 10px } #push { top: 50px }
</style></head><body id="body"><div id="box"><input id="field"><button id="push">x</button></div>
</body></html>"""

FOCUS_SCRIPT = """
(() => {
  window.log = [];
  const name = n => n === window ? "window" : n === document ? "document" : n && (n.id || n.localName) || null;
  const types = ["focus", "blur", "focusin", "focusout", "pointerdown",
    "pointerup", "pointercancel", "lostpointercapture", "gotpointercapture", "mousedown", "mouseup",
    "click", "keydown", "keyup", "change", "input", "compositionstart", "compositionupdate",
    "compositionend", "pointerout", "pointerleave", "mouseout", "mouseleave", "pointerover",
    "pointerenter", "mouseover", "mouseenter"];
  for (const type of types) window.addEventListener(type, event => {
    window.log.push([type, name(event.target),
      "relatedTarget" in event ? name(event.relatedTarget) : null]);
  }, true);
  window.state = () => {
    const matching = s => Array.from(document.querySelectorAll(s), name);
    const record = {
      events: window.log, hasFocus: document.hasFocus(), activeElement: name(document.activeElement),
      focus: matching(":focus"), focusVisible: matching(":focus-visible"),
      focusWithin: matching(":focus-within"), active: matching(":active"),
      value: document.getElementById("field").value,
    };
    window.log = [];
    return record;
  };
})()
"""

# A step is a list: an action and its arguments. `on_window_focus` makes the
# page focus an element whenever its window gets the focus. `move` puts the first
# element at the end of the second one with `moveBefore`, which keeps the focus.
WINDOW = {
    "field_focused": [["focus", "field"], ["window_blur"], ["window_focus"]],
    "nothing_focused": [["window_blur"], ["window_focus"]],
    "edited_field": [["focus", "field"], ["type", "a"], ["window_blur"], ["window_focus"]],
    "button_held": [["mouse", "move", 60, 60], ["mouse", "down", 60, 60], ["window_blur"],
                    ["window_focus"], ["mouse", "up", 60, 60]],
    "button_held_released_away": [["mouse", "move", 60, 60], ["mouse", "down", 60, 60],
                                  ["window_blur"], ["mouse", "up", 60, 60], ["window_focus"]],
    "space_held": [["focus", "push"], ["key", "keyDown", " ", 32], ["window_blur"],
                   ["window_focus"], ["key", "keyUp", " ", 32]],
    "composing": [["focus", "field"], ["compose", "ab"], ["window_blur"], ["window_focus"]],
    "moved_while_away": [["focus", "field"], ["window_blur"], ["focus", "push"], ["window_focus"]],
    "blurred_while_away": [["focus", "field"], ["window_blur"], ["blur", "field"],
                           ["window_focus"]],
    "moved_back_while_away": [["focus", "field"], ["window_blur"], ["focus", "push"],
                              ["focus", "field"], ["window_focus"]],
    "focused_anew_while_away": [["focus", "field"], ["window_blur"], ["blur", "field"],
                                ["focus", "push"], ["window_focus"]],
    "to_ancestor_while_away": [["tabindex", "box"], ["focus", "push"], ["window_blur"],
                               ["focus", "box"], ["window_focus"]],
    "to_descendant_while_away": [["tabindex", "box"], ["focus", "box"], ["window_blur"],
                                 ["focus", "push"], ["window_focus"]],
    "removed_while_away": [["focus", "push"], ["window_blur"], ["remove", "push"],
                           ["focus", "field"], ["window_focus"]],
    "focus_in_listener": [["on_window_focus", "push"], ["window_blur"], ["window_focus"]],
    "focus_moved_in_listener": [["on_window_focus", "push"], ["focus", "field"], ["window_blur"],
                                ["window_focus"]],
    "away_again": [["focus", "field"], ["window_blur"], ["focus", "push"], ["window_focus"],
                   ["window_blur"], ["window_focus"]],
    "reparented_while_away": [["focus", "push"], ["window_blur"], ["move", "push", "body"],
                              ["window_focus"]],
    "entered_and_reparented_while_away": [["focus", "field"], ["window_blur"], ["focus", "push"],
                                          ["move", "push", "body"], ["window_focus"]],
}

STYLES = {
    "rewrite_keeps_place": [["set", "color", "red"], ["set", "width", "1px"], ["set", "color", "blue"]],
    "remove_and_set_goes_last": [["set", "color", "red"], ["set", "width", "1px"],
                                 ["remove", "color"], ["set", "color", "blue"]],
    "custom_properties": [["set", "--A", " 1px  2px "], ["set", "--a", "x"], ["set", "--A", "3"],
                          ["remove", "--a"], ["set", "--b", ""], ["set", "width", "var(--A)"]],
    "invalid_is_ignored": [["set", "color", "red"], ["set", "color", "nonsense"],
                           ["set", "colour", "red"], ["set", "width", "1px; height: 2px"]],
    "empty_removes": [["set", "color", "red"], ["set", "width", "2px"], ["set", "color", ""]],
    "important": [["set", "color", "red", "important"], ["set", "color", "blue"],
                  ["set", "width", "1px", "IMPORTANT"], ["set", "height", "1px", "nope"],
                  ["set", "top", "1px !important"]],
    "keywords": [["set", "color", "INHERIT"], ["set", "WIDTH", "Auto"], ["set", "display", "revert"]],
    "css_text": [["text", "color: red; bogus: 1; width: 2px !important;; --x:1"], ["set", "color", "blue"],
                 ["text", ""]],
    "attribute": [["attribute", "color:red;width:3px"], ["set", "height", "4px"], ["remove", "color"]],
}

STYLE_SCRIPT = """
((scenarios) => {
  const names = ["color", "width", "height", "top", "display", "--A", "--a", "--b", "--x"];
  const out = {};
  for (const [name, steps] of Object.entries(scenarios)) {
    const e = document.createElement("div");
    document.body.appendChild(e);
    out[name] = steps.map(step => {
      let result = null;
      if (step[0] === "set") e.style.setProperty(step[1], step[2], step[3] || "");
      else if (step[0] === "remove") result = e.style.removeProperty(step[1]);
      else if (step[0] === "text") e.style.cssText = step[1];
      else if (step[0] === "attribute") e.setAttribute("style", step[1]);
      else throw new Error("unknown step " + step[0]);
      return {result, cssText: e.style.cssText, attribute: e.getAttribute("style"),
        properties: Array.from(e.style),
        values: Object.fromEntries(names.map(n => [n, e.style.getPropertyValue(n)]).filter(p => p[1] !== "")),
        priorities: names.filter(n => e.style.getPropertyPriority(n) !== "")};
    });
    e.remove();
  }
  return out;
})(SCENARIOS)
"""


def page_step(step: list) -> str | None:
    """The JavaScript of a step that the page itself does."""
    if step[0] == "move":
        moved, parent = (f"document.getElementById({element!r})" for element in step[1:])
        return f"{parent}.moveBefore({moved}, null)"
    if len(step) != 2:
        return None
    element = f"document.getElementById({step[1]!r})"
    return {
        "focus": f"{element}.focus()",
        "blur": f"{element}.blur()",
        "tabindex": f"{element}.tabIndex = 0",
        "remove": f"{element}.remove()",
        "on_window_focus": f"window.addEventListener('focus', () => {element}.focus())",
    }.get(step[0])


def mouse_step(command, step: list) -> None:
    kind = {"move": "mouseMoved", "down": "mousePressed", "up": "mouseReleased"}[step[1]]
    command("Input.dispatchMouseEvent", {
        "type": kind, "x": step[2], "y": step[3],
        "button": "none" if step[1] == "move" else "left",
        "buttons": 1 if step[1] == "down" else 0,
        "clickCount": 0 if step[1] == "move" else 1})


def time_zones(chrome: Path) -> dict:
    zones = {}
    before = os.environ.get("TZ")
    try:
        for zone in TIME_ZONES:
            os.environ["TZ"] = zone
            with offsets.LinuxChrome(chrome) as browser:
                zones[zone] = browser.evaluate(
                    "Intl.DateTimeFormat().resolvedOptions().timeZone")
    finally:
        os.environ.pop("TZ", None)
        if before is not None:
            os.environ["TZ"] = before
    return zones


# The page's window opens behind another one. The first `window_focus` brings it
# forward; `window_blur` minimizes it and a later `window_focus` restores it.
BEHIND = {
    "field_focused": [["focus", "field"], ["window_focus"]],
    "nothing_focused": [["window_focus"]],
    "focus_moved": [["focus", "field"], ["focus", "field"], ["focus", "push"], ["blur", "push"],
                    ["blur", "push"], ["focus", "field"], ["window_focus"], ["focus", "push"]],
    "blurred_before": [["focus", "field"], ["blur", "field"], ["window_focus"]],
    "to_ancestor": [["tabindex", "box"], ["focus", "push"], ["focus", "box"], ["window_focus"]],
    "focus_in_listener": [["on_window_focus", "field"], ["window_focus"]],
    "pressed": [["mouse", "move", 60, 20], ["mouse", "down", 60, 20], ["mouse", "up", 60, 20]],
    "activated_again": [["window_focus"], ["window_blur"], ["window_focus"]],
    "nothing_focused_later": [["focus", "field"], ["window_focus"], ["blur", "field"],
                              ["window_blur"], ["window_focus"]],
    "reparented": [["focus", "push"], ["move", "push", "body"], ["window_focus"]],
}


def window_open(chrome: Path, directory: Path) -> dict:
    page = directory / "behind.html"
    page.write_text(PAGE.replace("<head>", f"<head><script>{FOCUS_SCRIPT}</script>"),
                    encoding="utf-8")
    records = {}
    for name, steps in BEHIND.items():
        with offsets.LinuxChrome(chrome) as browser:
            harness = browser.harness
            port = harness._wait_for_devtools_endpoint(browser.profile, browser.process, timeout=30)
            target = browser.client.command("Target.createTarget", {
                "url": page.as_uri(), "newWindow": True, "background": True})["targetId"]
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=30) as reply:
                listed = {entry["id"]: entry for entry in json.load(reply)}
            client = harness._CdpWebSocket(listed[target]["webSocketDebuggerUrl"])

            def evaluate(expression: str):
                result = client.command("Runtime.evaluate",
                                        {"expression": expression, "returnByValue": True})
                if "exceptionDetails" in result:
                    raise RuntimeError(json.dumps(result["exceptionDetails"])[:500])
                return result["result"].get("value")

            def wait(expression: str) -> None:
                for _ in range(100):
                    if evaluate(expression):
                        return
                    time.sleep(0.05)
                raise RuntimeError(f"never true: {expression}")

            wait("document.readyState === 'complete' && !!document.getElementById('push')")
            time.sleep(0.4)
            if evaluate("document.visibilityState") != "visible":
                raise RuntimeError("the page behind is not visible")
            window = client.command("Browser.getWindowForTarget")["windowId"]

            def show(state: str) -> None:
                client.command("Browser.setWindowBounds",
                               {"windowId": window, "bounds": {"windowState": state}})

            minimized = False
            record = [evaluate("window.state()")]
            for step in steps:
                if step[0] == "window_focus":
                    if minimized:
                        show("normal")
                    else:
                        client.command("Page.bringToFront")
                    minimized = False
                    wait("document.hasFocus()")
                elif step[0] == "window_blur":
                    show("minimized")
                    minimized = True
                    wait("!document.hasFocus()")
                elif step[0] == "mouse":
                    mouse_step(client.command, step)
                else:
                    script = page_step(step)
                    if script is None:
                        raise ValueError(step)
                    evaluate(script)
                time.sleep(0.4)
                record.append(evaluate("window.state()"))
            records[name] = record
    return records


def window_focus(chrome: Path, directory: Path) -> dict:
    page = directory / "window.html"
    page.write_text(PAGE, encoding="utf-8")
    records = {}
    for name, steps in WINDOW.items():
        with offsets.LinuxChrome(chrome) as browser:
            command = browser.client.command
            browser.load(page)
            window = command("Browser.getWindowForTarget")["windowId"]

            def show(state: str) -> None:
                command("Browser.setWindowBounds",
                        {"windowId": window, "bounds": {"windowState": state}})
                for _ in range(100):
                    if browser.evaluate("document.hasFocus()") == (state == "normal"):
                        return
                    time.sleep(0.05)
                raise RuntimeError(f"the window did not become {state}")

            command("Page.bringToFront")
            show("normal")
            time.sleep(0.4)
            browser.evaluate(FOCUS_SCRIPT)
            record = [browser.evaluate("window.state()")]
            for step in steps:
                action = step[0]
                if (script := page_step(step)) is not None:
                    browser.evaluate(script)
                elif action == "type":
                    command("Input.insertText", {"text": step[1]})
                elif action == "compose":
                    command("Input.imeSetComposition",
                            {"text": step[1], "selectionStart": len(step[1]),
                             "selectionEnd": len(step[1])})
                elif action == "mouse":
                    mouse_step(command, step)
                elif action == "key":
                    command("Input.dispatchKeyEvent", {
                        "type": step[1], "key": step[2], "code": "Space", "text": step[2],
                        "windowsVirtualKeyCode": step[3]})
                elif action == "window_blur":
                    show("minimized")
                elif action == "window_focus":
                    show("normal")
                else:
                    raise ValueError(step)
                time.sleep(0.4)
                record.append(browser.evaluate("window.state()"))
            records[name] = record
    return records


def inline_styles(chrome: Path, directory: Path) -> dict:
    page = directory / "style.html"
    page.write_text("<!DOCTYPE html><html><head></head><body></body></html>", encoding="utf-8")
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        return browser.evaluate(STYLE_SCRIPT.replace("SCENARIOS", json.dumps(STYLES)))


def twice(capture):
    first, second = capture(), capture()
    if first != second:
        for name in first:
            if first[name] != second[name]:
                print(name, json.dumps(first[name]), json.dumps(second[name]), sep="\n",
                      file=sys.stderr)
        raise RuntimeError("the two captures differ")
    return first


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    parser.add_argument("--only", choices=["time-zone", "window-focus", "window-open", "inline-style"])
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)

    def write(name: str, content: dict) -> None:
        path = args.output / f"{name}-linux.json"
        document = {"chromium": offsets.CHROMIUM_VERSION, "platform": "linux", **content}
        path.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                        encoding="utf-8", newline="\n")
        print(f"wrote {path}")

    with tempfile.TemporaryDirectory(prefix="div-app-services-") as name:
        directory = Path(name)
        if args.only in (None, "time-zone"):
            write("time-zone", {"method": "a browser started with each TZ",
                                "zones": twice(lambda: time_zones(args.chrome))})
        if args.only in (None, "inline-style"):
            records = twice(lambda: inline_styles(args.chrome, directory))
            write("inline-style", {"method": "headless CDP, no layout", "scenarios": {
                name: {"steps": STYLES[name], "records": records[name]} for name in STYLES}})
        if args.only in (None, "window-focus"):
            records = twice(lambda: window_focus(args.chrome, directory))
            write("window-focus", {
                "method": "headless CDP; the window is minimized and restored",
                "record": "the state before the first step, then after each step",
                "scenarios": {name: {"steps": WINDOW[name], "records": records[name]}
                              for name in WINDOW}})
        if args.only in (None, "window-open"):
            records = twice(lambda: window_open(args.chrome, directory))
            write("window-open", {
                "method": "headless CDP; a second window opens in the background, comes to the "
                          "front or gets mouse input, then is minimized and restored",
                "record": "the state before the first step, then after each step",
                "scenarios": {name: {"steps": BEHIND[name], "records": records[name]}
                              for name in BEHIND}})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
