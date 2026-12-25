"""Record pinned Chromium 147's `accesskey` handling for
`divui/tests/access_key_oracle.rs`: what Alt with a letter does on Windows to
a button, a link, a text field, a checkbox, a label, a summary, an element
with only `tabindex`, a disabled button, two elements sharing a key, and a
cancelled `keydown`.

Trusted keys go through the DevTools input domain and the page is emulated
as focused. Windows only: the pinned Windows Chrome-for-Testing.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests/fidelity/fixtures/access-key-v1/chromium-windows.json"
VIEWPORT = (800, 600)

PAGE = """<!DOCTYPE html>
<html><head><style>
body { margin: 0; font: 16px/20px sans-serif; }
</style></head>
<body>
<button id="button" accesskey="b">button</button>
<a id="link" href="#x" accesskey="l">link</a>
<input id="field" accesskey="f" value="text">
<input id="check" type="checkbox" accesskey="c">
<label id="label" for="labelled" accesskey="m">label</label><input id="labelled">
<details id="details"><summary id="summary" accesskey="s">summary</summary>body</details>
<div id="div" tabindex="0" accesskey="d">div</div>
<span id="plain" accesskey="p">plain</span>
<button id="disabled" disabled accesskey="x">disabled</button>
<button id="first" accesskey="t">first</button><button id="second" accesskey="t">second</button>
<button id="upper" accesskey="U">upper</button>
<script>
window.log = [];
window.cancelKeydown = false;
const name = el => el ? (el.id || el.nodeName) : null;
for (const type of ['keydown', 'keyup', 'keypress', 'click', 'focus', 'blur', 'change', 'input',
                    'mousedown', 'mouseup', 'toggle']) {
  window.addEventListener(type, e => {
    if (type === 'keydown' && cancelKeydown && e.key !== 'Alt') e.preventDefault();
    const entry = [type, name(e.target)];
    if (type === 'click') entry.push(e.detail, e.clientX, e.clientY, e.isTrusted);
    if (type.startsWith('key')) entry.push(e.key, e.altKey);
    log.push(entry);
  }, true);
}
window.state = () => ({
  focused: name(document.activeElement),
  checked: document.getElementById('check').checked,
  open: document.getElementById('details').open,
  hash: location.hash,
  visible: document.activeElement && document.activeElement.matches(':focus-visible'),
});
window.settle = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
</script>
</body></html>
"""

# name: (letter, shift, cancel keydown, presses)
SCENARIOS = {
    "button": ("b", False, False, 1),
    "link": ("l", False, False, 1),
    "field": ("f", False, False, 1),
    "check": ("c", False, False, 1),
    "label": ("m", False, False, 1),
    "summary": ("s", False, False, 1),
    "div": ("d", False, False, 1),
    "plain": ("p", False, False, 1),
    "disabled": ("x", False, False, 1),
    "shared_once": ("t", False, False, 1),
    "shared_twice": ("t", False, False, 2),
    "upper_with_lower_letter": ("u", False, False, 1),
    "alt_shift": ("b", True, False, 1),
    "keydown_cancelled": ("b", False, True, 1),
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import windows_chrome

    results = {}
    with tempfile.TemporaryDirectory(prefix="div-access-key-oracle-") as directory:
        page_path = Path(directory) / "access-key.html"
        page_path.write_text(PAGE, encoding="utf-8")
        with windows_chrome.WindowsChrome(
            args.chrome or windows_chrome.DEFAULT_CHROME, *VIEWPORT, 1.0
        ) as browser:
            # With Alt held, Windows sends keys as system keys and the letter's
            # character as a system character (WM_SYSKEYDOWN, WM_SYSCHAR).
            def key(kind, key_name, code, vk, modifiers, text=None):
                params = {"type": kind, "key": key_name, "code": code,
                          "windowsVirtualKeyCode": vk, "modifiers": modifiers,
                          "isSystemKey": bool(modifiers & 1) or key_name == "Alt"}
                if text is not None:
                    params["text"] = text
                    params["unmodifiedText"] = text
                browser.client.command("Input.dispatchKeyEvent", params)

            for name, (letter, shift, cancel, presses) in SCENARIOS.items():
                browser.load(page_path)
                browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                browser.evaluate("settle()", await_promise=True)
                browser.evaluate(f"cancelKeydown = {'true' if cancel else 'false'}; log = []")
                alt = 1
                modifiers = alt | (8 if shift else 0)
                shown = letter.upper() if shift else letter
                vk = ord(letter.upper())
                code = f"Key{letter.upper()}"
                for _ in range(presses):
                    key("rawKeyDown", "Alt", "AltLeft", 18, alt)
                    if shift:
                        key("rawKeyDown", "Shift", "ShiftLeft", 16, modifiers)
                    key("rawKeyDown", shown, code, vk, modifiers)
                    key("char", shown, code, vk, modifiers, text=shown)
                    key("keyUp", shown, code, vk, modifiers)
                    if shift:
                        key("keyUp", "Shift", "ShiftLeft", 16, alt)
                    key("keyUp", "Alt", "AltLeft", 18, 0)
                    browser.evaluate("settle()", await_promise=True)
                results[name] = {
                    "letter": letter, "shift": shift, "cancel_keydown": cancel,
                    "presses": presses,
                    "log": browser.evaluate("log"),
                    "state": browser.evaluate("state()"),
                }
    oracle = {
        "chromium": windows_chrome.CHROMIUM_VERSION,
        "platform": "windows",
        "viewport": VIEWPORT,
        "page": PAGE,
        "scenarios": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(oracle, indent=1) + "\n", encoding="utf-8", newline="\n")
    for name, result in results.items():
        print(name, json.dumps(result["state"]))
        print("   ", json.dumps(result["log"]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
