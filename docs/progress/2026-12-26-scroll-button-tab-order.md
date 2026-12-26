# Scroll buttons in the Tab order, 26 December 2026

**What changed.** Tab stops at a container's scroll buttons first, then at the container itself unless something in it is a stop, then at its content. Shift+Tab goes the same way back. Before, Div had the buttons after the content.

**Evidence.** `tests/fidelity/fixtures/tab-after-detach-v1/chromium-linux.json`, part `tab_order`: Chrome 147.0.7727.50, real key input, both directions, with plain text and with a button in the container. Capture: `tools/qualification/capture_tab_after_detach_oracle.py`; two runs are identical, and the older parts of the file came out unchanged.

**Verify.** `cargo test -p div-engine --lib focus_navigation`: `scroll_buttons_come_before_their_scroller_in_the_tab_order` and `a_starting_point_after_a_scroller_is_after_the_scroller_itself`.

**Named gaps.** The accessibility tree still lists the buttons after the content; no recording covers it. Not recorded either: a `tabindex` out of range, the scrollbar of a right-to-left viewport, nested editing hosts. Every Tab walks the subtree of each container that overflows.
