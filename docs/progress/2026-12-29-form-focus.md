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

## Focus callers after the repair

- Pointer moves in menus and selects, focus on their containers, popover
  entry and Tab wrapping, and popup focus return use `prevent_scroll`.
  Navigation panel and sidebar close also preserve the page when returning
  focus. Dialog uses native modal entry, traversal and restoration.
- Keyboard navigation reveals menu items (including submenus and typeahead),
  menubar triggers, navigation links, tabs, radio buttons, accordion headers
  and roving groups. Select reveals only within its list. Slider presses
  already preserve scroll. Form validation and its hidden control's handoff
  reveal the visible control.
- The editor's keyboard input tracks the caret, so taking focus preserves
  the text viewport. The find field, Markdown edits, Notes creation and
  search, and the guide's focus-on-open field use ordinary focus. Markdown's
  link scrolling targets a separate preview. Divui's C facade, scroll button
  and native element examples use ordinary focus. Window activation and the
  internal document transitions for clipboard, drop and validation are
  separate operations.

No recording under `tests/fidelity` covers these popup or editor scroll
positions. On Windows before the caller changes, hovering the half-visible
menu item moved its list from 10 to 0 and focusing the editor moved its
viewport from 800 to 0. The dialog already preserved the page position.

After the caller changes, Windows and Linux each passed 229 tests with
no failures or ignored tests. The Linux runner verified `9d7cc70d`.
Reproduce with `cargo test --locked` and each of these argument lists.

```text
-p div-components --test popup_focus --test pinned_select --test form_focus
-p div-components --test navigation_components --test disclosure_controls --test component_states
-p div-components --lib menu -- select popover dialog popup roving_focus combobox tabs radio accordion sidebar form
-p divui --features testing,ffi-integration --test focus_options --test native_focus
-p editor --bin editor tests::
-p markdown --bin markdown tests::
-p notes --bin notes tests::
```

## Sources

Original work. The caller choices follow the supplied interaction requirements
and the existing Div primitives (Radix UI ledger entry M0005 for roving focus).
[HTML Standard, focus management APIs](https://html.spec.whatwg.org/multipage/interaction.html#focus-management-apis).
[Pinned Chrome 147 focus options recording](../../tests/fidelity/fixtures/focus-options-v1/chromium-linux.json).
