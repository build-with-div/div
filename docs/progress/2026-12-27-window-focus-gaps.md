# A window's first activation, and a focus that moves while it is away (27 December 2026)

Two differences from Chrome 147 that [the record of 26 December](2026-12-26-window-focus-start.md) named are closed.

- **First activation:** if no element has ever been focused, a new window's document hears the window's `focus` twice, as in Chrome. If an element has been focused, it hears it once, even if the element has lost the focus again. A listener that focuses an element at the first of the two events doesn't stop the second.
- **`:focus-within` while the window is away:** when the window goes, nothing matches any more. If the focus then moves, the elements that it enters match: the new focused element and its ancestors, except those that contained the old one too and did not match before. `:focus` stays without a match until the window is back.
- **`Document::enter_window`** is public now: an embedder or a headless test plays the start of a window with it, then `set_window_focus(true)`. The documentation of `div::window` has a part about the focus.
- **Recordings:** `capture_app_services_oracle.py` installs its listeners in the page's head and plays 17 more scenarios: 10 for a window that goes away and 7 for one that opens behind another. Two identical runs of the pinned Linux Chrome each; the 12 older scenarios came out as before. `crates/divui/tests/window_focus.rs` compares all 1168 values and has no named difference left.
- **The check on X11:** `crates/divui/tests/x11_focus.rs` now also opens a second window, activates it and comes back. The field must hear `blur`, draw without its `:focus` style, then hear `focus` and draw it again.
- **Not proven yet:** the new X11 steps with real windows run in the hardening workflow, which has not run them. Without a window the test passes. The recordings are Linux Chrome's; Windows Chrome is not recorded.
- **Gap:** while the window is away, `move_before` can give the focused element an ancestor that it did not have before. Such an ancestor does not match `:focus-within` in Div until the window is back; what Chrome does is not recorded. The recorded moves are to an ancestor.

**Verify:** `cargo test -p divui --test window_focus --test run_document_focus`; `cargo test -p divui --lib window_focus`; `cargo test -p div-engine --lib window_focus`; without a window, `cargo test -p divui --features linux --test x11_focus`.
