# Intersections, the end of a scroll, selector searches and custom events (27 December 2026)

- **`IntersectionObserver`**: root, `rootMargin`, `scrollMargin`, thresholds, `take_records`, `unobserve`, `disconnect`. It measures at the end of `begin_frame`; the callbacks run in the next event turn. The engine answers in `div-engine/src/intersection.rs`.
- **`scrollend`**: once after a script's scroll, a turn of the wheel, a finished or stopped smooth scroll, a pan and a fling. Scroll events and scroll ends wait in one ordered queue. A frame delivers up to two batches of them, as Chromium does; before, an event caused by a listener waited for the next frame.
- **`query_selector`, `query_selector_all`, `matches`, `closest`** on `Document` and `Element`. `:scope` is the element that is searched from; in a style sheet it stays the root element.
- **`Event::with_detail` and `detail`**: application data on an event, as `CustomEvent`.
- **Evidence:** `observer-events-v1`, recorded twice from pinned Linux Chromium 147 by `tools/qualification/capture_observer_events_oracle.py`: 54 trees of boxes at 1x, 1.25x, 1.5x and 2x, 18 scripted scrolls, a wheel and a held finger, 61 selector questions, 20 margins and 9 threshold lists.
- **Verify:** `cargo test -p divui --features async,testing --test observer_events_oracle --test intersection_observer --test native_scroll_events`; `cargo test -p div-engine --lib scroll_notifications`.
- **Gaps against Chromium:** at a fractional scale Chromium scrolls the page, and places a transformed box, on whole device pixels, and Div does not (at most half a device pixel; the cases are listed in the test). Selecting text past an edge ends a scroll with every step. The margin after the last child of a scroller is missing from its scroll range.
- **Not built:** `MutationObserver`, `requestIdleCallback`, `scrollsnapchange` and `scrollsnapchanging`.
