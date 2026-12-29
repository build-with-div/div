# Form focus scroll on rejected submission

`FormState::focus_first_error` calls `Element::focus()` after its validation batch sets the error. The divui method moved focus without scrolling. It now shares `focus_with`'s default reveal with the Document facade used by the C API. The engine updates layout before calculating the scroll destination, so the reveal uses the field's position after its message appears. Select options explicitly suppress the default reveal because they already scroll their own list.

Chrome 147's `focus-options-v1` records a scrollTop of 460 for a fully hidden target and 10 for a partially visible target, with 0 in both cases under `preventScroll`. The recorded cases cover offsets after focus. There is no recording of a rejected submit that inserts an error message and moves the focused field in the same operation. Label activation, Tab and dialog or popover autofocus use separate focus paths. Their offscreen reveal behavior was outside this repair.

The Windows negative control (`test --locked -p div-components --test form_focus`) focused the invalid field and showed the message but left the field centered at y=310 in a scrollport centered at y=48. The regression tests cover both directions of reveal within a short scrollport and a direct `focus()` call immediately after a layout mutation.

Windows and Linux both passed `div-components` targets `form_focus`, `press_focus_ring`, and
`tabs_focus_ring` and unit filters `form` and `select` (35 tests), the
`divui` focus, scroll and form targets including `focus_options` (64 tests),
`div-engine --lib scroll_into_view` (29 tests), and the `div-ffi`
`scroll_reveal_insets` target and `focus` unit filter (13 tests). The Linux
runner verified commit `5f31f063` with no failures or ignored tests. The
renderer census was not run.

## Sources

Original work. [HTML Standard, focus management APIs](https://html.spec.whatwg.org/multipage/interaction.html#focus-management-apis). [Pinned Chrome 147 focus options recording](../../tests/fidelity/fixtures/focus-options-v1/chromium-linux.json).
