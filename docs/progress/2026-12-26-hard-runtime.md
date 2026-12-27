# 26 December 2026: App run time, pointer dispatch and C interface repairs

- **Destroyed pointer targets.** Boundary, capture, tap and double-click events skip an element that an earlier listener of the same input destroyed. The input used to end with `StaleHandle`, and the elements that remain lost their `mouseover`, `mouseenter`, `pointermove` and `mousemove`. A release or cancel whose target is gone still ends the armed drag and the text selection of its press.
- **Windows.** While the app runs, a window that cannot be built (a zero, negative or NaN size) is reported to the first open window's `on_error`, or to standard error, and counts as closed. A panic in `on_close_requested`, or in a cleanup of a closing window, is reported. A handler that panicked prevented nothing, so its window closes, as with a throwing `beforeunload` listener (HTML, "prompt to unload"). The handler now runs with its window's document current.
- **Animation events.** Rust and C keep the newest 65,536 events that nobody took (`ANIMATION_EVENT_QUEUE_LIMIT`). `divui.h` states that a program that polls has to do so regularly.
- **Smaller ones.** `cancel_animation_frame` drops the callback after its borrow. A task whose scope is gone can be polled again, for example beside a timeout.
- **C input.** Pointer dispatch, hit testing, focus movement and animation events accept an element without a live handle: the target is null, listeners on its ancestors run, and a release always ends the capture. Hit testing returns the nearest ancestor that has a handle, or null.
- **Lists.** The numbers of a list's items are counted in one walk and kept until a node changes. Debug build on Windows, `list-style: decimal inside`: 1,000 items take 0.37 s for the first layout and 0.05 s for the accessibility tree, 8,000 items 1.86 s and 0.30 s.
- **Nesting.** `Document` states how deep elements may nest on 8 MiB of stack: 128 levels, 32 in a debug build. Measured on Windows with `DIV_TEST_NESTING`, the first kinds of box to overflow are tables (`display: table` in each other: between 73 and 74 levels in a debug build, 240 and 256 in release), then grids (107 and 109, 253 and 257) and flex boxes (116 and 118, 265 and 269); inline boxes come last (300 and 306, 734 and 742).

Verify, on Windows: `cargo test -p div-dom -p div-engine -p divui -p div-ffi --features "divui/windows divui/async divui/dialog divui/menu divui/http divui/testing div-ffi/windows" --lib --test pointer_destroyed_targets --test tasks --test animation_frames --test app_resilience --test nesting_depth`.

Named gaps:

- The nesting limits were measured on Windows only; on Linux the test draws the 32 levels of a debug build.
- Layout time doubles with each level for multi-column boxes directly in each other (16 levels: 6 s in a debug build; 28 overflow the stack) and for `display: table-cell` boxes in each other without a table (16 levels: 10 s). `div-layout` did this before; `Document` says to keep those below ten levels.
- A deeper tree still ends the program with a stack overflow. Refusing it, or drawing on a stack that grows, is not done.
- When the system refuses to create a window while the app runs, the app still ends (`div-platform`, `desktop.rs`).
- Where a listener destroys the target of the same input, what Chrome 147 sends for the rest of that input is recorded for presses and releases only (`pointer-removed-target-v1`), not for enter and leave listeners.

## Sources

Original work.
