# notifications-v1

What a page in pinned Chromium sees of its `Notification` objects, and what the
browser asks of the desktop's notification service
(`org.freedesktop.Notifications`). A stand-in for that service on a private
session bus records each call and plays the user who clicks and dismisses.

- `chromium-linux.json`: for each scenario the permission it starts with, its
  steps, and one record for each step: the value of the step's script, the
  events since the step before (name, type, `cancelable`, whether the target is
  that notification), and the calls the service got. A hint has its D-Bus type,
  and its value where that is a number or a truth value.

What it shows, besides the order of the events:

- `silent` is `false` when it is not given.
- `close()` right after the constructor does nothing; after `show` it works.
- `click` is not cancelable and brings nothing to the front. `window.focus()` in
  its listener does, in the same setup.
- A notification that the service refuses still gets `show`.
- `requireInteraction` is the timeout 0 and the urgency 2. `renotify` changes
  nothing in the calls.

`crates/divui/tests/notifications.rs` replays the events and attributes, and
`crates/div-platform/src/notification/linux.rs` compares the calls.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), headless.
- Run on 27 December 2026 by `tools/qualification/capture_notification_oracle.py`
  in a loopback-only network namespace under `dbus-run-session`. The script
  captures everything twice and the two were equal. The file has the sha256
  `699de795f281a85df912b80fdf4faad806c6c946a266c851138cd053cc5d3a39`.
