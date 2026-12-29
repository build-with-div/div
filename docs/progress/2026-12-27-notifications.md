# Desktop notifications (27 December 2026)

- **What an app gets:** `div::Notification` in the form of the web's `Notification` (feature `notification`): title, body, icon, tag, renotify, silent, require interaction; `show`, `click`, `error` and `close`; permission. Guide: `site/src/content/docs/docs/services/notifications.mdx`, with what an installed app must register.
- **Windows:** toast notifications for an unpackaged app. The app is known by its id under `Software\Classes\AppUserModelId`; an installer writes that key, or `request_permission` does for the user and never changes an installer's.
- **Linux:** `org.freedesktop.Notifications` over the D-Bus crate that the accessibility bridge already uses. No new crate in any lockfile.
- **Tests for apps:** `TestApp` shows nothing and keeps the notifications; the test sets the permission, clicks and dismisses.
- **Evidence:** `tests/fidelity/fixtures/notifications-v1`, a new capture of the pinned Chrome with a stand-in notification service. It decided four things: `silent` is a plain `bool`, `close()` before `show` does nothing, a click raises no window by itself, and `require_interaction` is also the urgency "critical".
- **Also changed:** `WindowHandle::focus` shows a minimized window again. winit's `focus_window` has no effect on one.
- **Image files:** the desktops read images from files, so Div writes them to `notifications` in the app's cache folder and deletes those that nothing has used for 30 days.
- **Verify:**
  - `cargo test -p div-platform --features "windows notification" --lib notification` (on Linux `linux` for `windows`)
  - `DIV_REQUIRE_SESSION_BUS=1 dbus-run-session -- cargo test -p div-platform --features "linux notification" --test notification_service`
  - `cargo test -p divui --features "notification testing" --lib notification` and `--test notifications`
- **Different from Chrome on purpose:**
  - A notification that the desktop refuses is an `error` with a reason; Chrome fires `show`.
  - Without `renotify` a replacement asks the Linux desktop for no sound; Chrome sends the same call with and without it.
- **Not checked:** no test shows a real notification. Try one by hand on Windows (first with an id that Windows does not know, then a click, a dismissal, a click in the notification centre, and the app's switch in the system's settings) and one each on GNOME and KDE, and call `focus` on a minimized window on both systems.
- **Left:** a click after the app has ended starts nothing (Windows needs a COM activator, Linux D-Bus activation); buttons, pictures, badge, timestamp, `dir`, `lang` and `data`; the desktop portal for Flatpak and Snap; on Linux a tag replaces only what this run has shown.
