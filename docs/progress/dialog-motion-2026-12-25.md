# Dialog, Alert Dialog and Sheet open and close animations (components, 25 December 2026)

- **What changed:** shadcn's `animate-in`/`animate-out` utilities from tw-animate-css (v1.4.0, MIT, vendored) are now Div keyframes in `crates/div-components/src/motion.rs`, one `@keyframes` per combination shadcn uses, with tw-animate's variables put in. The `filter: blur(0)` the originals animate is left out because it draws nothing.
  - Dialog and Alert Dialog: `fade-in-0 zoom-in-95` and `fade-out-0 zoom-out-95`, `duration-200`, `ease`.
  - Sheet: `slide-in-from-*` and `slide-out-to-*` by side, `ease-in-out`, 500 ms in and 300 ms out.
  - Classes apply by `data-state` (and `data-side`).
- **Centring:** the dialogs' centring moved from `transform: translate(-50%, -50%)` to the `translate` property, as Tailwind 4's `translate-x-[-50%]` does, so the zoom's `transform` keeps it.
- **Kept until the exit ends:** the new `primitives::presence::after_exit` waits for the part's own exit animation to end or be cancelled, matched by name, before the `<dialog>` closes. Without an animation it closes at once, so headless primitives are unchanged. This is the behaviour Radix documents for its Presence, written from scratch. A cancelled opening animation or a child's animation does not count (tests).
- **Tooltip follows its trigger:** a dialog focuses its first control while still zooming in, which opens a tooltip on it. The tooltip now places itself again on every frame the trigger's box changes while open, as Floating UI's `autoUpdate` does for Radix.
- **Engine gaps (tests ignored, minimal cases sent to the engine lane):**
  - CSS animations do not run on `::backdrop`: the overlay's fade (`the_overlay_fades_in`). The computed `animation-name` is set; a static `::backdrop` rule applies.
  - From before: grid auto-placement (`media_spans_two_rows_beside_the_title_from_sm`).
- **Tests:**
  - New: `it_zooms_in_and_out_and_stays_until_its_exit_ends`, which checks 0.95 scale and opacity 0 at the start, half-faded at 100 ms of the exit and closed after it, focus back on the trigger. Also the presence tests and the motion selector test.
  - Existing geometry and close tests settle the 500 ms of motion first, with `test_support::end_motion`. The gallery tests now check that a closing dialog is still shown before its exit ends.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 211 passed, 2 ignored (above), 2 failed. The failures are the `primitives::toggle` tests from big/more-components, unrelated;
  - `test -p components-gallery`: 9 + 1 passed; the gallery renders its 56 pictures, settled (800 ms).
- **Not yet:** the popups (popover, hover card, menus, select, tooltip) — next change.
- **Needs census:** no.
