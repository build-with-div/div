# What the Windows job runs after the renderer contract (26 December 2026)

- **Why:** on the batch pull request `windows-msvc` and `python-accountability` stop at the renderer contract, so nothing after it had been seen there.
- **Broken and repaired:** `app::tests::leaving_the_window_dispatches_pointerleave_not_pointercancel` in `divui` failed. It is built with a desktop feature only, and
  the suites run on `next` have none. It sent the cursor as platform pointer 1. The window adapter's cursor is pointer 0; the other ids are touches, and touches stopped
  hovering in `e27f3f00`. The test now sends pointer 0, as the adapter does. No product code changed.
- **Broken where OpenGL works, and repaired:** the ignored test `present_functions_on_real_surfaces` made OpenGL's present fail with a frame of the wrong size.
  Since `3618d9ee` such a frame is drawn again as a late resize, so nothing fell back to software. The test now sends a frame without its last row. GitHub's Windows
  machines have no OpenGL and skip this case; the X11 step of `hardening.yml` asks for it. No product code changed.
- **Verify the second:** `DIV_T2_EXPECT=software,opengl,auto-runtime cargo test -p div-platform --lib --features div-platform/windows present_tests -- --ignored`
  on a desktop with OpenGL. It opens windows. It passed here on a private Windows desktop; X11 was not run.
- **Verify the first:** `cargo test -p divui --lib --features divui/windows,divui/async,divui/dialog,divui/menu,divui/http,divui/testing app::tests`.

## Sources

Original work.
