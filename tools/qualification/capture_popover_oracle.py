"""Record pinned Chromium 147's popover behaviour (HTML "The popover
attribute") for `divui/tests/popover_oracle.rs`.

Each scenario builds a page, runs a script and records an event log: the
`beforetoggle` and `toggle` events (target, old and new state, whether
cancelable, source), pointer and focus events where they matter, and the
`:popover-open` state of the popovers involved. Trusted pointer and key
input goes through the DevTools input domain, so light dismiss and Escape
run as they do for a user.

Windows only: it uses the pinned Windows Chrome-for-Testing, at device scale 1.
The page is emulated as focused, as a window the user works in is.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/popover-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
button { display: block; width: 120px; height: 30px; margin: 0; padding: 0; }
#outside { position: absolute; left: 600px; top: 500px; width: 100px; height: 50px; }
</style></head>
<body>
<div id="outside">outside</div>
<input id="plain-input" style="position: absolute; left: 600px; top: 400px; width: 100px">
<button id="opener" popovertarget="a">open a</button>
<button id="hider" popovertarget="a" popovertargetaction="hide">hide a</button>
<button id="shower" popovertarget="a" popovertargetaction="show">show a</button>
<form><button id="submitter" popovertarget="a">submit</button></form>
<div id="a" popover style="left: 400px; top: 0; margin: 0; width: 200px; height: 100px">
  a
  <input id="a-input" autofocus>
  <div id="a-child" popover style="left: 250px; top: 0; margin: 0; width: 100px; height: 50px">a child</div>
  <button id="d-opener" popovertarget="d">open d</button>
</div>
<div id="b" popover style="left: 0; top: 200px; margin: 0; width: 100px; height: 50px">b</div>
<div id="d" popover style="left: 300px; top: 200px; margin: 0; width: 100px; height: 50px">d</div>
<div id="m" popover="manual" style="left: 0; top: 300px; margin: 0; width: 100px; height: 50px">m</div>
<div id="h" popover="hint" style="left: 300px; top: 300px; margin: 0; width: 100px; height: 50px">h</div>
<div id="u">plain <span id="styled" popover>styled text</span></div>
<dialog id="dlg" popover>dialog popover</dialog>
<script>
window.log = [];
const record = event => {
  const entry = [event.type, event.target.id || event.target.nodeName];
  if (event.type === 'beforetoggle' || event.type === 'toggle') {
    entry.push(event.oldState, event.newState, event.cancelable,
               event.source ? (event.source.id || event.source.nodeName) : null);
  }
  log.push(entry);
};
for (const type of ['beforetoggle', 'toggle']) {
  for (const el of document.querySelectorAll('[popover]')) el.addEventListener(type, record);
}
for (const type of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'keydown', 'keyup']) {
  document.addEventListener(type, record);
}
document.addEventListener('focusin', event => log.push(['focusin', event.target.id || event.target.nodeName]));
window.openState = () => [...document.querySelectorAll('[popover]')]
  .filter(el => el.matches(':popover-open')).map(el => el.id);
window.focused = () => document.activeElement ? (document.activeElement.id || document.activeElement.nodeName) : null;
window.reset = () => {
  for (const el of [...document.querySelectorAll('[popover]')].reverse()) {
    if (el.matches(':popover-open')) el.hidePopover();
  }
  document.activeElement && document.activeElement.blur && document.activeElement.blur();
  log = [];
};
for (const id of ['a', 'b', 'd', 'm', 'h', 'u', 'dlg']) window[id] = document.getElementById(id);
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
</script>
</body></html>
"""

STYLE_SCRIPT = """
(() => {
  const props = ['display', 'position', 'top', 'right', 'bottom', 'left', 'margin-top', 'margin-left',
    'width', 'height', 'border-top-width', 'border-top-style', 'border-top-color', 'padding-top',
    'padding-left', 'overflow-x', 'overflow-y', 'color', 'background-color'];
  const styled = document.getElementById('styled');
  const hidden = getComputedStyle(styled).display;
  styled.showPopover();
  const shown = Object.fromEntries(props.map(p => [p, getComputedStyle(styled).getPropertyValue(p)]));
  const r = styled.getBoundingClientRect();
  const backdrop = Object.fromEntries(['display', 'position', 'top', 'left', 'pointer-events', 'background-color']
    .map(p => [p, getComputedStyle(styled, '::backdrop').getPropertyValue(p)]));
  styled.hidePopover();
  const dlg = document.getElementById('dlg');
  dlg.showPopover();
  const dialog = [getComputedStyle(dlg).display, getComputedStyle(dlg).position];
  dlg.hidePopover();
  return {hidden, shown, rect: [r.x, r.y, r.width, r.height], backdrop, dialog};
})()
"""

# (name, steps). A step is ("js", expression) evaluated (awaited), ("click", id or [x, y]),
# ("key", name), or ("settle",). After the steps the scenario records log, openState
# and focused.
SCENARIOS = [
    ("show_hide_events", [
        ("js", "a.showPopover()"), ("settle",),
        ("js", "a.hidePopover()"), ("settle",),
    ]),
    ("cancel_show", [
        ("js", "a.addEventListener('beforetoggle', e => e.preventDefault(), {once: true}); a.showPopover()"),
        ("settle",),
    ]),
    ("coalesced_toggle", [
        ("js", "a.showPopover(); a.hidePopover()"), ("settle",),
    ]),
    ("toggle_api", [
        ("js", "log.push(['ret', a.togglePopover()]); log.push(['ret', a.togglePopover(true)]);"
               "log.push(['ret', a.togglePopover({force: false})]); log.push(['ret', a.togglePopover(false)])"),
        ("settle",),
    ]),
    ("source_option", [
        ("js", "a.showPopover({source: document.getElementById('opener')})"), ("settle",),
    ]),
    ("auto_closes_sibling", [
        ("js", "a.showPopover(); b.showPopover()"), ("settle",),
    ]),
    ("nested_stays", [
        ("js", "a.showPopover(); document.getElementById('a-child').showPopover()"), ("settle",),
    ]),
    ("invoker_nesting", [
        ("js", "a.showPopover()"), ("settle",),
        ("click", "d-opener"), ("settle",),
    ]),
    ("light_dismiss_outside", [
        ("js", "a.showPopover()"), ("settle",),
        ("click", "outside"), ("settle",),
    ]),
    ("light_dismiss_onto_focusable", [
        ("js", "a.showPopover()"), ("settle",),
        ("click", "plain-input"), ("settle",),
    ]),
    ("light_dismiss_cancelled_pointerdown", [
        ("js", "a.showPopover(); document.addEventListener('pointerdown', e => e.preventDefault(), {once: true})"),
        ("settle",),
        ("click", "outside"), ("settle",),
    ]),
    ("light_dismiss_inside", [
        ("js", "a.showPopover()"), ("settle",),
        ("click", [420, 10]), ("settle",),
    ]),
    ("light_dismiss_nested", [
        ("js", "a.showPopover(); document.getElementById('a-child').showPopover()"), ("settle",),
        ("click", [420, 10]), ("settle",),
    ]),
    ("manual_survives", [
        ("js", "m.showPopover(); a.showPopover()"), ("settle",),
        ("click", "outside"), ("settle",),
        ("key", "Escape"), ("settle",),
    ]),
    ("escape_topmost", [
        ("js", "a.showPopover(); document.getElementById('a-child').showPopover()"), ("settle",),
        ("key", "Escape"), ("settle",),
        ("key", "Escape"), ("settle",),
    ]),
    ("button_toggles_and_focus_returns", [
        ("click", "opener"), ("settle",),
        ("key", "Escape"), ("settle",),
    ]),
    ("button_toggle_again", [
        ("click", "opener"), ("settle",),
        ("click", "opener"), ("settle",),
    ]),
    ("button_actions", [
        ("click", "hider"), ("settle",),
        ("click", "shower"), ("settle",),
        ("click", "shower"), ("settle",),
        ("click", "hider"), ("settle",),
    ]),
    ("submit_button_ignored", [
        ("js", "document.querySelector('form').addEventListener('submit', e => e.preventDefault())"),
        ("click", "submitter"), ("settle",),
    ]),
    ("hint_keeps_auto", [
        ("js", "a.showPopover(); h.showPopover()"), ("settle",),
        ("js", "b.showPopover()"), ("settle",),
    ]),
    ("hint_escape", [
        ("js", "a.showPopover(); h.showPopover()"), ("settle",),
        ("key", "Escape"), ("settle",),
    ]),
    ("errors", [
        ("js", "for (const [name, f] of [['plain', () => u.showPopover()], ['plain-hide', () => u.hidePopover()],"
               "['detached', () => { const p = document.createElement('div'); p.popover = 'auto'; p.showPopover(); }],"
               "['detached-hide', () => { const p = document.createElement('div'); p.popover = 'auto'; p.hidePopover(); }],"
               "['twice', () => { a.showPopover(); a.showPopover(); }], ['hidden-hide', () => b.hidePopover()]]) {"
               "try { f(); log.push([name, 'ok']); } catch (e) { log.push([name, e.name]); } }"),
        ("settle",),
    ]),
    ("attribute_change", [
        ("js", "a.showPopover()"), ("settle",),
        ("js", "a.setAttribute('popover', 'manual')"), ("settle",),
        ("js", "a.setAttribute('popover', 'auto')"),
        ("js", "a.showPopover()"), ("settle",),
        ("js", "a.setAttribute('popover', '')"), ("settle",),
        ("js", "a.removeAttribute('popover')"), ("settle",),
        ("js", "a.setAttribute('popover', '')"),
    ]),
    ("removal", [
        ("js", "b.showPopover()"), ("settle",),
        ("js", "window.parent_ = b.parentNode; b.remove()"), ("settle",),
        ("js", "parent_.appendChild(b)"),
    ]),
    ("show_in_beforetoggle_hides_other", [
        ("js", "a.addEventListener('beforetoggle', e => { if (e.newState === 'open') b.showPopover(); }, {once: true});"
               "a.showPopover()"),
        ("settle",),
    ]),
]


def element_centre(browser, element_id: str) -> tuple[float, float]:
    rect = browser.evaluate(
        f"(() => {{ const r = document.getElementById('{element_id}').getBoundingClientRect();"
        " return [r.x + r.width / 2, r.y + r.height / 2]; })()")
    return rect[0], rect[1]


def click(browser, x: float, y: float) -> None:
    for event_type in ("mousePressed", "mouseReleased"):
        browser.client.command("Input.dispatchMouseEvent", {
            "type": event_type, "x": x, "y": y, "button": "left", "buttons": 1 if event_type == "mousePressed" else 0,
            "clickCount": 1,
        })


def key(browser, name: str) -> None:
    codes = {"Escape": (27, "Escape"), "Enter": (13, "Enter")}
    code, dom_code = codes[name]
    for event_type in ("rawKeyDown", "keyUp"):
        browser.client.command("Input.dispatchKeyEvent", {
            "type": event_type, "key": name, "code": dom_code, "windowsVirtualKeyCode": code,
        })


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-popover-oracle-") as directory:
        page_path = Path(directory) / "popover.html"
        page_path.write_text(PAGE, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            browser.load(page_path)
            styles = browser.evaluate(STYLE_SCRIPT)
            for name, steps in SCENARIOS:
                browser.load(page_path)
                # The page behaves as focused, so focus events fire as a
                # focused window's do from the first step on.
                browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                browser.evaluate("reset()")
                for step in steps:
                    if step[0] == "js":
                        browser.evaluate(step[1])
                    elif step[0] == "settle":
                        browser.evaluate("settle()", await_promise=True)
                    elif step[0] == "click":
                        target = step[1]
                        x, y = element_centre(browser, target) if isinstance(target, str) else target
                        click(browser, x, y)
                    elif step[0] == "key":
                        key(browser, step[1])
                results[name] = {
                    "log": browser.evaluate("log"),
                    "open": browser.evaluate("openState()"),
                    "focused": browser.evaluate("focused()"),
                }
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "page": PAGE,
        "styles": styles,
        "scenarios": [[name, [list(step) for step in steps], results[name]] for name, steps in SCENARIOS],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({"styles": styles}, indent=1))
    for name, _steps, result in oracle["scenarios"]:
        print(name, json.dumps(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
