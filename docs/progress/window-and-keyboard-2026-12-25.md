# Window size and state, keys, and what a page hears of its window (25 December 2026)

- **Windows:** `WindowHandle` sets the size, its limits, `maximize`, `minimize`, `restore`, `set_fullscreen`, `set_resizable` and `set_decorations`; `state()` and `size()` are reactive. `WindowSpec` opens a window maximized or fullscreen. A size asked for stays within the limits.
- **Page:** `Document::viewport` and `device_pixel_ratio`; `resize`, once a frame and first in it; `visibility_state` and `visibilitychange` when the window is minimized.
- **Keys:** `Event::code` and `location`; `Key` names Insert, the modifiers, the lock keys, Pause and Print Screen; native `keyCode` for punctuation and the keypad; a modifier's own flag on its keydown; the name of a key held with Alt. Ctrl+Insert, Shift+Insert and Shift+Delete copy, paste and cut.
- **Tests:** `TestApp::resize`, `set_visibility_state`, `key_down`, `key_up`.
- **Text:** bidi runs for shaping no longer come from ICU. On Windows its data file `icudtl.dat` was missing (the start-up message), so a string shaped whole, such as SVG text or an alternative text, kept Hebrew and Arabic in left-to-right order.
- **Evidence:** `native-keys-v1` (pinned Windows Chrome, keys posted to its hidden window on a private desktop) and `window-events-v1` (pinned Linux Chrome). On Linux the bidi runs are compared with ICU's.
- **Verify:** `div-platform`: `--lib`, `--test window_state` (a real window on a private desktop; `DIV_WINDOW_STATE=all` adds maximizing and fullscreen); `divui`: `--lib`, `--test window_events_oracle`; `div-text`: `--lib`.
- **Gaps:** no Linux capture of native keys; on Linux the browser and launch keys have no `code`; no `copy`, `cut` and `paste` events; Wayland does not tell a window that it is minimized; media and browser keys have a text and a code but no `Key`.
