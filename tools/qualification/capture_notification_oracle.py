#!/usr/bin/env python3
"""Capture pinned Chromium 147 for desktop notifications: what a page sees of
its `Notification` objects, and what the browser asks the desktop for.

A stand-in for the desktop's notification service (`org.freedesktop.Notifications`,
the Desktop Notifications Specification) runs on a private session bus. It
records each call and plays the user: it clicks and dismisses. So nothing
appears on any screen.

- `chromium-linux.json`: for each scenario the steps, the page's record (each
  event in order, and what a script returned), and the calls the service got.

Run it in a network namespace whose only interface is loopback, and on a bus
of its own: `unshare --user --map-root-user --net`, bring `lo` up, then
`dbus-run-session -- python3 tools/qualification/capture_notification_oracle.py
--chrome PATH`. Everything is captured twice and must match.
`crates/divui/tests/notifications.rs` and
`crates/div-platform/src/notification/linux.rs` read the JSON.
"""

from __future__ import annotations

import argparse
import http.server
import json
from pathlib import Path
import sys
import threading
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/notifications-v1"
PORT = 8147
ORIGIN = f"http://127.0.0.1:{PORT}"

NAME = "org.freedesktop.Notifications"
PATH = "/org/freedesktop/Notifications"
INTERFACE = """<node><interface name="org.freedesktop.Notifications">
<method name="GetCapabilities"><arg direction="out" type="as"/></method>
<method name="GetServerInformation"><arg direction="out" type="s"/><arg direction="out" type="s"/>
<arg direction="out" type="s"/><arg direction="out" type="s"/></method>
<method name="Notify"><arg direction="in" type="s"/><arg direction="in" type="u"/>
<arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="s"/>
<arg direction="in" type="as"/><arg direction="in" type="a{sv}"/><arg direction="in" type="i"/>
<arg direction="out" type="u"/></method>
<method name="CloseNotification"><arg direction="in" type="u"/></method>
<signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
<signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
</interface></node>"""

# The page's side. `make` shows a notification and logs its events.
PAGE_SCRIPT = """
window.log = [];
window.made = {};
window.make = (name, title, options) => {
  const n = made[name] = new Notification(title, options);
  for (const type of ['show', 'click', 'error', 'close'])
    n.addEventListener(type, event => log.push([name, type, event.cancelable, event.target === n]));
  return n;
};
window.read = n => Object.fromEntries(['title', 'body', 'dir', 'lang', 'icon', 'tag', 'renotify',
  'silent', 'requireInteraction', 'data'].map(key => [key, n[key]]));
window.attempt = make => { try { return read(make()); } catch (error) { return [error.name]; } };
for (const type of ['focus', 'blur'])
  addEventListener(type, () => log.push(['window', type]));
document.addEventListener('visibilitychange', () => log.push(['document', document.visibilityState]));
"""

# `run` evaluates a script and records its value. `click` and `dismiss` are
# the user's, on the notification with that title. `cover` opens another tab
# in front of the page.
SCENARIOS = {
    "attributes": ["granted", [
        ["run", "[Notification.name, Notification.length, Notification.permission]"],
        ["run", "attempt(() => new Notification('a'))"],
        ["run", "attempt(() => new Notification(''))"],
        ["run", "attempt(() => new Notification('b', {body: 'x\\ny', tag: 't', renotify: true, "
                "silent: true, requireInteraction: true}))"],
        ["run", "attempt(() => new Notification('c', {silent: false}))"],
        ["run", "attempt(() => new Notification('d', {renotify: true}))"],
        ["run", "attempt(() => new Notification('e', {renotify: true, tag: ''}))"],
        ["run", "attempt(() => new Notification())"],
    ]],
    "click_then_dismiss": ["granted", [
        ["run", "make('one', 'first', {body: 'from Ann'}), log.length"],
        ["click", "first"],
        ["dismiss", "first"],
        ["run", "made.one.close()"],
    ]],
    "replaced_by_tag": ["granted", [
        ["run", "make('one', 'first', {tag: 'a'}), make('two', 'second'), 0"],
        ["run", "make('three', 'third', {tag: 'a'}), 0"],
        ["click", "third"],
        ["dismiss", "third"],
        ["dismiss", "second"],
    ]],
    "replaced_again": ["granted", [
        ["run", "make('one', 'first', {tag: 'a'}), 0"],
        ["run", "make('two', 'second', {tag: 'a', renotify: true}), 0"],
        ["run", "make('three', 'third', {tag: 'a', renotify: true, silent: true}), 0"],
    ]],
    "closed_by_the_page": ["granted", [
        ["run", "make('one', 'first'), 0"],
        ["run", "made.one.close(), made.one.close(), log.length"],
        ["run", "make('two', 'second').close(), log.length"],
        ["run", "made.two.close()"],
        ["dismiss", "second"],
    ]],
    "closed_by_its_click": ["granted", [
        ["run", "make('one', 'first').addEventListener('click', event => event.target.close()), 0"],
        ["click", "first"],
    ]],
    "click_raises_the_page": ["granted", [
        ["run", "make('one', 'first'), 0"],
        ["cover"],
        ["click", "first"],
        ["run", "[document.visibilityState, document.hasFocus()]"],
    ]],
    "click_calls_window_focus": ["granted", [
        ["run", "make('one', 'first').addEventListener('click', () => window.focus()), 0"],
        ["cover"],
        ["click", "first"],
        ["run", "[document.visibilityState, document.hasFocus()]"],
    ]],
    "prevented_click": ["granted", [
        ["run", "make('one', 'first').addEventListener('click', event => event.preventDefault()), 0"],
        ["cover"],
        ["click", "first"],
        ["run", "[document.visibilityState, document.hasFocus()]"],
    ]],
    "refused_by_the_desktop": ["granted", [
        ["run", "make('one', 'refused'), 0"],
    ]],
    "options": ["granted", [
        ["run", "make('one', 'a < b & \"c\"', {body: '<b>1 & \"2\"</b>\\nnext'}), 0"],
        ["run", "make('two', 'silent', {silent: true}), 0"],
        ["run", "make('three', 'loud', {silent: false}), 0"],
        ["run", "make('four', 'stays', {requireInteraction: true}), 0"],
    ]],
    "denied": ["denied", [
        ["run", "Notification.permission"],
        ["run", "make('one', 'first'), log.length"],
        ["run", "Notification.requestPermission()"],
    ]],
    "nobody_asked": ["prompt", [
        ["run", "Notification.permission"],
        ["run", "make('one', 'first'), log.length"],
    ]],
    "asking_when_granted": ["granted", [
        ["run", "Notification.requestPermission()"],
        ["run", "Notification.permission"],
    ]],
}


class Desktop:
    """The stand-in notification service."""

    def __init__(self) -> None:
        self.calls: list = []
        self.shown: dict[str, int] = {}
        self.next = 0
        self.connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        interface = Gio.DBusNodeInfo.new_for_xml(INTERFACE).interfaces[0]
        self.connection.register_object(PATH, interface, self._call, None, None)
        self.loop = GLib.MainLoop()
        threading.Thread(target=self.loop.run, daemon=True).start()
        owned = threading.Event()
        Gio.bus_own_name_on_connection(self.connection, NAME, Gio.BusNameOwnerFlags.NONE,
                                       lambda *_: owned.set(), None)
        if not owned.wait(10):
            raise RuntimeError("the notification service's name is taken: use dbus-run-session")

    def forget(self) -> None:
        self.calls, self.shown, self.next = [], {}, 0

    def _call(self, _connection, _sender, _path, _interface, method, parameters, invocation) -> None:
        if method == "GetCapabilities":
            answer = GLib.Variant("(as)", (["actions", "body", "body-markup", "persistence"],))
        elif method == "GetServerInformation":
            answer = GLib.Variant("(ssss)", ("stand-in", "div", "1", "1.2"))
        elif method == "Notify":
            _app, replaces, icon, summary, body, actions, _, timeout = parameters.unpack()
            hints = parameters.get_child_value(6)
            pairs = [hints.get_child_value(index) for index in range(hints.n_children())]
            typed = {pair.get_child_value(0).get_string(): pair.get_child_value(1).get_variant()
                     for pair in pairs}
            self.calls.append(["Notify", {
                "replaces": replaces, "app_icon": bool(icon), "summary": summary, "body": body,
                "actions": actions, "timeout": timeout,
                # The browser's own files and pictures differ from run to run.
                "hints": {name: [value.get_type_string()]
                          + ([value.unpack()] if value.get_type_string() in "byiu" else [])
                          for name, value in sorted(typed.items())}}])
            if summary == "refused":
                invocation.return_dbus_error("org.freedesktop.Notifications.Error", "no")
                return
            if not replaces:
                self.next += 1
            number = replaces or self.next
            self.shown = {title: other for title, other in self.shown.items() if other != number}
            self.shown[summary] = number
            answer = GLib.Variant("(u)", (number,))
        else:
            number, = parameters.unpack()
            self.calls.append(["CloseNotification", number])
            answer = None
            # 3: closed by a call.
            GLib.idle_add(self.signal, "NotificationClosed", "(uu)", (number, 3))
        invocation.return_value(answer)

    def signal(self, name: str, signature: str, values: tuple) -> bool:
        self.connection.emit_signal(None, PATH, NAME, name, GLib.Variant(signature, values))
        return False

    def click(self, title: str) -> None:
        GLib.idle_add(self.signal, "ActionInvoked", "(us)", (self.shown[title], "default"))

    def dismiss(self, title: str) -> None:
        # 2: dismissed by the user.
        GLib.idle_add(self.signal, "NotificationClosed", "(uu)", (self.shown[title], 2))


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<!DOCTYPE html><title>page</title><p>page")

    def log_message(self, *_args) -> None:
        pass


def capture(chrome: Path, desktop: Desktop) -> dict:
    records = {}
    for name, (permission, steps) in SCENARIOS.items():
        desktop.forget()
        with offsets.LinuxChrome(chrome) as browser:
            command = browser.client.command
            command("Browser.setPermission", {"permission": {"name": "notifications"},
                                              "setting": permission, "origin": ORIGIN})
            command("Page.navigate", {"url": f"{ORIGIN}/"})
            for _ in range(100):
                if browser.evaluate(f"location.origin === {ORIGIN!r} && document.readyState === 'complete'"):
                    break
                time.sleep(0.05)
            command("Page.bringToFront")
            time.sleep(0.4)
            browser.evaluate(PAGE_SCRIPT)
            record = []
            for action, *argument in steps:
                entry = {}
                if action == "run":
                    entry["value"] = browser.evaluate(argument[0], await_promise=True)
                elif action == "cover":
                    command("Target.createTarget", {"url": "about:blank"})
                else:
                    getattr(desktop, action)(argument[0])
                time.sleep(0.8)
                entry["log"] = browser.evaluate("log.splice(0)")
                entry["calls"], desktop.calls = desktop.calls, []
                record.append(entry)
            records[name] = {"permission": permission, "steps": steps, "records": record}
    return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    desktop = Desktop()
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    first, second = capture(args.chrome, desktop), capture(args.chrome, desktop)
    if first != second:
        for name in first:
            if first[name] != second[name]:
                print(name, json.dumps(first[name]), json.dumps(second[name]), sep="\n",
                      file=sys.stderr)
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION, "platform": "linux",
        "method": "headless CDP with a stand-in notification service on a private session bus",
        "record": "after each step: the script's value, the events since the step before, and "
                  "the calls the service got, with each hint's D-Bus type",
        "scenarios": first,
    }
    args.output.mkdir(parents=True, exist_ok=True)
    path = args.output / "chromium-linux.json"
    path.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n",
                    encoding="utf-8", newline="\n")
    print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
