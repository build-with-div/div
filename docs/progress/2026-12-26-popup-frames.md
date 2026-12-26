# The window loop gets popups again (26 December 2026)

- **What an app saw:** on Windows and X11 a press on a `<select>` opened its list, but nothing was drawn. The invisible list still took the keys and the next press. The same path shows the date, time and colour pickers, `datalist` suggestions and the menus of `Element::set_context_menu`, so they were invisible too.
- **Cause:** the window loop never holds an `App`. It holds the `WindowApp` that `Controller::take_commands` puts around it, for `App::new(..).run()`, `App::run` and `App::run_document` alike. `WindowApp` passed on `PlatformEvent::ScreenArea`, so the document left its popups to windows of their own. It did not pass on `PlatformApplication::popup_frames`, so the trait's default answered "nothing new" and no such window opened.
- **Repair:** `WindowApp` passes on `popup_frames`. It was the only method of the trait that it lacked. No other type in the workspace wraps a `PlatformApplication`.
- **Why nothing noticed:** `tests/native_popup_windows.rs` calls the methods of `App` itself. The check of the packed demos renders each program's first frame with `DIV_RENDER_PNG`, which opens no window and no popup. The example runs under Xvfb open windows but press no control with a popup.
- **Tests** (`crates/divui/src/app_spec.rs`), all through the boxed application from `Controller::take_commands`, with the calls the window loop makes:
  - a select's list in a declared window and in a single window: one popup below the select, no further redraw while nothing changes, a press on its last option chooses it, then no popup is left;
  - the date, time and colour pickers, and (feature `menu`) an element's context menu: one popup each;
  - `the_window_loops_application_passes_on_every_method` compares the trait's methods with those of `WindowApp` and names the missing ones.

  Without the repair these five fail: no frame is given, and the last test names `popup_frames`. `datalist` has no test of its own here.
- **Verify:** `cargo test -p divui --features "windows async menu dialog http testing" --lib app_spec` and `--test native_popup_windows`. On Linux use `linux` for `windows`.
- **Left:**
  - Text fields have no context menu of their own (cut, copy, paste); only `set_context_menu` opens one. Chrome shows one.
  - The code that makes the popup windows (`div-platform/src/popup_windows.rs`) has still not run in a real window. Open a select once on Windows and once on X11.
  - If the system refuses a popup's window, the error is reported, but the list stays open and undrawn until its content changes or it closes (`WindowState::sync_popups`). It should then be drawn inside the window.
