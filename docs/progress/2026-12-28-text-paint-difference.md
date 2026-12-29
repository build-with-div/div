# What a difference in the text paint test says (28 December 2026)

On the Windows runner, `a_text_with_a_style_from_layout_takes_its_new_paint` failed once, in one of its
330 cases: "first line around a span: -webkit-text-fill-color on main (changed: true)". The cause is
**not known**, and nothing in the product changed here. The cases did not fail again in 410,000 rounds
under Windows (153,000 of them that place and property, 242,000 at the commit that failed)
and 1,700 under Linux: with 1 to 4 threads, up to 8 processes, different numbers of processors, a new hash seed and
new addresses in each process, and with the heap filled with other bytes. One build's 345 pictures were
equal between processes too. So the test now says what it sees when it fails:

- how many pixels differ, their box, the first six with their colors, and how many of them are still
  as before the change (a repaint that is missing), or that only the PNG files differ;
- whether the changed page and the new page draw the same picture again, and whether a second new page
  equals the first (a drawing that is not always the same).

The test fails as before: no tolerance, no second try.

Verify: `cargo test -p divui --features async,http,testing --test text_paint_change`.
`a_difference_names_its_box_and_its_pixels` checks the message on pages with known squares. With the fill
color taken out of the check for a new text paint, the test fails for `p`, not for `main`, and says that
all 266 differing pixels are as before the change.

Named gap: the intermittent failure itself. Its next occurrence should be read from the message.

## Sources

Original work.
