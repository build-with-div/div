# Long lists, many components and changes of color

**What changed.** A frame after a change of colors, shadows, outlines or text lines lays nothing out and keeps scroll ranges and hit boxes; anonymous text and a fieldset's content box are painted in their node's current style. A child edit restyles only the siblings and `:has()` elements that some selector can make differ, and keeps the layout of the other children. Painting leaves out what a scroller or the viewport cuts off. Hit order, state scan and the identities of retained scenes cost less; the last are made on request (`set_retained_scene_enabled`).

**Causes.** One component rule such as `.peer:disabled ~ .label` made every inserted node restyle its parent's whole subtree. An appended row dropped the layout of all rows. Every frame recorded the whole page.

**Numbers** (release, Windows, old and new build in turn on a machine busy with other builds, 1,000 rows, the best of three medians of nine, ms). Color 66 to 7.9, text 66 to 21.6, append 77 to 23.6, remove one row under `:nth-child` 288 to 110 with its restyle. The same old build had 35.5 for text on a quieter machine. Mounting 1,000 rows 1,487 to 682. One run each: mounting 5,000 rows 5,749 to 2,999 (0.60 a row), 320 components with a frame after each 151,029 to 3,867. 80 components, best of two: 6,164 to 439; a debug build now takes 8,568.

**Verify.** `long_list_frames` (divui) and `mount_many` (div-components) are the examples that measure. Tests: `sibling_rules`, `child_list_layout`, `offscreen_paint`, `text_paint_layout` (div-engine), `paint_only_changes`, `text_paint_change` (divui).

**Left.** A new color under `::first-line`, `::first-letter` or a line clamp still lays out its paragraph. A layout frame still walks every fragment, so it grows with the page: about 110 ms at 5,000 rows on the busy machine. 5,000 rows without any sheet are one paragraph of inline boxes and were recorded in quadratic time; not measured again.

Sources: Original work.
