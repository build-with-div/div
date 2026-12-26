# What the Windows job runs after the renderer contract (26 December 2026)

- **Why:** on the batch pull request `windows-msvc` and `python-accountability` stop at the renderer contract, so nothing after it had been seen there.
- **Broken and repaired:** `app::tests::leaving_the_window_dispatches_pointerleave_not_pointercancel` in `divui` failed. It is built with a desktop feature only, and
  the suites run on `next` have none. It sent the cursor as platform pointer 1. The window adapter's cursor is pointer 0; the other ids are touches, and touches stopped
  hovering in `e27f3f00`. The test now sends pointer 0, as the adapter does. No product code changed.
- **Verify:** `cargo test -p divui --lib --features divui/windows,divui/async,divui/dialog,divui/menu,divui/http,divui/testing app::tests`.

## Sources

Original work.
