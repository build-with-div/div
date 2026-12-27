# Popups in real windows, proved (26 December 2026)

- **Before:** `crates/div-platform/src/popup_windows.rs` had never run in a real window.
- **The check:** `crates/divui/tests/popup_windows.rs` runs an app with a select, a date field and an element with a context menu. A second thread plays the user and knows the app only by the system's windows. On Windows it runs on a desktop object of its own and posts its input to its own windows. On X11 it uses xdotool, and only where `DIV_X11_INPUT` is set.
- **Seen on Windows** (scale 1): the list opened at the select's lower edge, outside the window, 120x59. The date picker opened at 242x272 below its field, the menu at the pointer at 160x58. Each was owned by the app's window, wasn't activated, and `PrintWindow` returned its content. A press in the popup chose option C, 22 January and "Paste", and the page got the value. A choice, a press outside, Escape and a move of the window each closed the popup's window. Closing the app with an open list ended it normally.
- **Faults found and repaired** (`div-platform`):
  - After a choice in a popup, a press on the window at the very point it was last pressed was taken to be at the popup's point, so the select didn't open again. The system reports no move to a point where the pointer already was. The window and each popup now keep their own pointer position.
  - Popup windows ignored touch input. Touches now reach the page like the mouse. Tested only as far as the coordinates; no touch was sent.
  - On Windows a closed window and its popup stayed on the screen after `App::run` returned, until the process ended. They are now hidden first.
- **Hosted runs:** the Windows job's desktop tests include the check. `hardening.yml` has a new step for X11 with openbox.
- **Verify:** `cargo test -p divui --features "windows menu async" --test popup_windows`, and `cargo test -p div-platform --features windows --lib popup_windows`.
- **Not proved yet:** the X11 half has not run; the hosted step is its first run. It checks places, sizes, focus and values, not pixels.
- **Left:** scales other than 1, several monitors, a popup that changes its size while open, and `datalist` suggestions in a real window. If the system refuses a popup's window, the list still stays open and undrawn.
