# An open select list follows its options

26 December 2026.

- **The list.** While a drop-down's list is open it shows its options as they are: added, removed, reordered, disabled, hidden, with another text, label,
  group or font. It is sized and placed again and stays scrolled as far as it was. Before, it showed the options from the moment it opened, and a click
  could choose another option than the one under the pointer.
- **What is marked** stays at its place in the list, whichever option is there then, as in Chrome. Labels of groups, lines and hidden options count as
  places. Enter and Tab choose what is at the place, a disabled option too. Where the place is gone or holds no option, nothing is marked, Enter chooses
  nothing, and the next key goes on from the place the list opened at. Escape, or the focus going elsewhere, chooses what is at the place a key marked
  last, and leaves nothing chosen when no option is there.
- **A select that gets `size` or `multiple`** closes its list, without events.
- **The selected option of a closed select** stays selected when others are placed before it, when its group is disabled, or when the select becomes a
  list box. When it leaves, the first enabled option is selected (HTML's selectedness setting algorithm). Before, Div looked for the first enabled option
  each time, and a select whose chosen option left showed none.
- Options in a group with `display: none` are no rows any more.
- The selected options of a select are found in one walk over its options, not one walk for each option. A frame with a closed select of 1,000 options
  took 974 ms in a debug build on Windows and takes 7 ms.

Evidence: `lists-linux.json` in `native-popups-v1`, 108 cases from pinned Chromium 147, each captured twice with the same result
(`capture_native_popups_oracle.py --only lists`), and the HTML Standard, section 4.10.7.

Verify: `cargo test -p divui --features async,testing,windows --test native_controls_oracle --test native_popup_windows --test
form_controls_under_change --test select_oracle`.

Named gaps:

- The pointer isn't recorded: headless Chromium's lists take none. In Div a press chooses the row it is on, and what the pointer marked stays at its place
  until the pointer moves. Whether Chrome marks the row under a resting pointer after a change is open.
- That the list stays scrolled, and moves with a select that moved, isn't recorded either. A select that only moves leaves its list where it is.
- An option that a program takes out and puts back itself loses its selectedness unless it had been chosen or has `selected`; in HTML it keeps it.
- A value that a program gave a select before its options came goes on waiting for its option: when that option leaves again, none is selected. After
  the HTML Standard the first enabled one is.
- An option with `selected` that comes after a program or the user has chosen another doesn't take over, as it does in the HTML Standard.
- A list box that becomes a drop-down shows its first enabled option, but an option placed before that one later takes its place.
- A list of 1,000 options takes seconds to open and to follow a change in a debug build; release builds weren't measured.
