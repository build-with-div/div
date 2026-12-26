# Native popups in windows of their own (engine, 25 December 2026)

Branch `engine/native-popup-windows`, from bbe2dc09.

- **What changed:** a select's list, the date, time and colour pickers, and context menus with their submenus used to be drawn inside the window (big/native-popups 25faadb2). Where the platform can place windows (Windows, X11), each is now a window of its own and may reach past its owner, as far as the work area of the owner's monitor.
- **Platform** (`div-platform/src/popup_windows.rs`):
  - The platform sends the work area as `PlatformEvent::ScreenArea` (in logical pixels from the client area) when the window opens, moves, resizes or changes scale.
  - After each owner frame it asks `PlatformApplication::popup_frames` and opens, moves, repaints or closes popup windows to match.
  - Windows: an owned tool window without a task-bar entry, shown with `SW_SHOWNOACTIVATE` and made `WS_EX_NOACTIVATE`, so neither showing nor pressing it takes the focus from the page. X11: an override-redirect drop-down window.
  - Popups close with their owner, because the owner's state owns them. Pointer and wheel input over a popup reach the App in the owner's coordinates; keys stay with the owner.
- **App** (`divui/src/native_popup.rs`):
  - `arrange` places a popup within the screen area instead of the viewport: below its control, or above where there is more room.
  - A change of the area closes open popups, as a window move does in Chrome.
  - In this mode popups aren't drawn over the page.
- **Tests:** `cargo test -p divui --features "async http testing windows" --test native_popup_windows`, 3 pass:
  - a list reaches past the window's lower edge, and a press there chooses an option, with input and change;
  - near the screen's edge the list opens above, and a move closes it;
  - without a screen area the list stays inside the window.

  `native_popups_draw` (5) and `native_controls_oracle` (3) still pass.
- **Not run in a real window:** the window code builds for Windows (`cargo check`) and Linux (`cargo check`). No run in a real window was made on Windows, because it would take the keyboard focus on a computer in use, and the Linux test system has no virtual X server. No Chrome capture: headless Chrome draws no popup windows, so the placement follows the rule recorded in `arrange`, and the events are those of the `native-popups-v1` fixture.
- **Gaps:**
  - Wayland can't place windows, so popups stay inside the window there.
  - X11 uses the whole monitor, not its work area (a panel can cover a popup).
  - On a monitor with a different scale, a popup uses its owner's scale.
  - Popup windows have no drop shadow and no accessibility tree of their own.
  - A pointer leaving a popup window for the desktop sends no leave to the popup.
