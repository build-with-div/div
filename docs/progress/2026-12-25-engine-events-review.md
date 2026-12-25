# Review of the engine's events and top layer, 25 December 2026

- What: a custom property from one `::backdrop` rule, or from `set_backdrop_style`, reaches `var()` in every other rule, and `revert` goes back to the user agent's backdrop; `::selection` rules use the same cascade. An element that enters or leaves the top layer is laid out again, so it moves out of a transformed ancestor even when none of its styles change. Removing the `value` attribute of an untouched control empties it (a range gets its midpoint), and a changed or removed `value` or `placeholder` attribute asks for a frame.
- Evidence: CSS Variables 1 and CSS Cascade 5 (the cascade comes before `var()`; `revert`), CSS Position 4 (the viewport is a top-layer element's containing block), HTML "the input element" (dirty value flag, range default).
- Tests: `div-engine --test frame_state`: `custom_properties_reach_every_rule_of_a_backdrop`, `a_laid_out_element_moves_to_the_viewport_when_it_enters_the_top_layer`, `a_removed_value_attribute_empties_an_untouched_control`. Each failed before its fix.
- Behaviour change: `set_backdrop_style` is now under `!important` author rules, like a `style` attribute.
- Already fixed on `next`: hit testing of a dialog that only fades in (new test `a_dialog_that_only_fades_in_takes_presses_beside_it`), the backdrop's `rem` and `em` at other scales, `rem` in timelines, Space on a button after the window was away, decoded canvas sources that were never dropped.
- Gaps: no new Chrome capture; `::selection` with custom properties across rules has no test of its own; `revert-layer` in a pseudo-element's rules is not rolled back to the earlier layer.
- Clean-up: the user agent rules of `dialog:modal` are still in two sheets (`dialog.rs`, `top_layer.rs`).
