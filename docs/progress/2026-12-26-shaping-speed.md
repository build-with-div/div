# Unspaced mixed text and long texts (26 December 2026)

Owning subsystem: `crates/div-text`; one part in `crates/div-layout`.

## What an app saw

1. "你好👍", "สวัสดี😀" or "नमस्ते🙏" in a font without these characters drew
   only missing-glyph boxes, for the letters too. With a space before the emoji
   the text was right. Listing a font for each part didn't help.
2. A long text in one node (a log, an article) stopped the window: every line
   took a number of steps that grew with the square of the whole text.
3. A long Chinese paragraph in a font without Chinese took a number of steps
   that grew with the cube of its length, each time it was shaped.

## Cause and repair

1. Adjacent characters without a glyph were one piece, and a face was taken
   only if it had all of them. Now `shaper/font_fallback.rs` chooses the face
   for each grapheme cluster (CSS Fonts 4, section 5.3 "Cluster matching"): the
   first face of the font's list that supports it, inside its `unicode-range`,
   else an installed font. Neighbours with the same face are shaped together.
   For clusters that no listed face has, one installed font for all of them is
   still tried first, so a text that found one keeps it. If there is none, the
   letters and the emoji next to them are asked for apart, then each cluster.
2. `ShapeResult::glyph_range_for_char_range` searched a list from its start for
   each glyph of the run. The clusters of a run are in order, so
   `clusters.rs` now finds a line's glyphs with a binary search. The line
   breaker had a second cause: for each line it searched all the text behind it
   for break opportunities. It now searches until the line is full
   (`LineBreaker::break_opportunities`).
3. The search that compared every glyph's cluster with every other one is gone;
   what has no glyph is marked in one pass, and all replaced pieces go into the
   result in one pass.

The same fault in neighbouring code, repaired too:

- letter and word spacing, and both kinds of justification, searched the run
  again for the advance of each character;
- letter spacing went through all cursive ranges for each character;
- replacing the characters of a second listed face, or of a face with a
  `unicode-range`, copied all runs for each piece;
- an installed font replaced single characters and not whole clusters. A
  sequence that the font joins to one picture, such as "👩🏽‍💻", was drawn once
  for each of its parts. Now one face draws the whole cluster, as the listed
  faces did already.

## Results that change

- Boxes become letters and emoji.
- Where one listed face had all missing neighbours but an earlier listed face
  had some of them, the earlier face now draws those.
- A listed face no longer draws characters outside its `unicode-range`.
- A cluster whose mark comes from an installed font takes its base letter from
  that font too.

A cluster in one face is what Chrome was recorded to do with listed faces
(`2026-12-26-shaper-font-per-character.md`, "xe" with U+0301). For installed
fonts there is no recording; the change follows CSS Fonts 4, section 5.3.

The recorded pages were not compared for this change. It can move pixels, so
the pixel comparison has to run.

## Tests

`shaping::long_text_tests` and `shaping::clusters::tests` in `div-text`, and
`a_limited_break_search_finds_the_first_opportunities`,
`opportunities_found_step_by_step_are_those_of_the_whole_text` and
`breaking_a_long_text_searches_bytes_in_proportion_to_it` in
`crates/div-layout/src/inline/line_breaker.rs`. The tests of long texts count
steps at 300 and 1200 characters and allow six times as many for four times the
text. With counters in the old loops they failed:

| Test | 300 characters | 1200 characters |
| --- | --- | --- |
| all lines of a text | 270,900 | 17,294,400 |
| letter spacing | 45,150 | 720,600 |
| justification | 135,450 | 2,161,800 |
| fallback to an installed font | 27,180,601 | 1,730,882,401 |

The break search looked at 76,562 bytes for 2000 characters and at 1,188,646
for 8000. The tests of the texts in point 1 failed with boxes in the old code.
The tests with installed fonts say nothing where a font is missing; the fonts
of Windows 11 have every part.

Results on Windows: all `div-text` tests, the unit tests of `div-canvas` and
`div-layout`, `multi_run_width`, `chromium_traces` and twelve text and line
tests of `div-layout`: 2758 passed, 0 failed, 4 ignored.

## What is left

- An installed font is asked for with the first character of a cluster, so
  "1\u{fe0f}\u{20e3}" in Arial takes a text font and not the emoji font.
- A variation selector from U+E0100 on and the tag characters of a flag such as
  England's need a glyph of their own in the cluster matching, so such a
  cluster can stay a box. Its neighbours are drawn now.
- A line of `pre-wrap` text still searches its whole paragraph, up to the next
  line feed, for break opportunities.
- `ShapeResult::sub_range` looks at every run of a text for each line. That is
  one comparison for each run, but a long text of many short runs still takes
  more than its share.
