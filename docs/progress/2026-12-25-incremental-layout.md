# Incremental layout (25 December 2026)

Branch `engine/incremental-layout`, from `next`. Fast-mode record. Original work.

- **What it does:** `div_layout::LayoutCache` keeps every box's results (fragments by constraint space, intrinsic sizes, facts about its subtree) from one layout to the next. A small change lays out the changed box and its ancestors; every other box returns its kept fragment.
- **What changed** is found by the DOM itself (`div-dom/src/layout_changes.rs`): the node arena keeps a copy of a node from before its first mutable access after a layout, and the next layout compares. Every field of a node is named there, so a new one does not compile until it is placed. A document field that layout reads must report its own changes (the top layer does).
- **What a change drops:** the node and its ancestors; the whole subtree if descendants can read the change (display, text, fonts, direction, ...) or if it is inside columns; otherwise also the node's children.
- **Fragment trees share their children** (`fragment_children.rs`): a list is copied only when it is changed. The passes over a finished tree look first and copy only the lists on the way to a change (`fragment_changes.rs`).
- **A layout with no changed input** returns the last tree, and the hit map is kept with it. Typing in a one-line text field is such a layout: its value and scroll offset are painted, not laid out, unless the field is as wide as its value. A textarea's value is an input, because its lines set what it scrolls. Shadows, border colours, backgrounds and opacity count only in columns, below a line clamp and where a fragment keeps the style. Debug builds check that layout reads no attribute whose changes are left out.
- **List numbers** depend on the items before them. A change of the tree, of `display` or of `start`, `reversed` or `value` lays out the numbered items with inside markers again.
- **The checker** (`retained_check.rs`, feature `check-retained-layout`, on in the tests of div-layout and div-engine) lays every result out again with nothing kept and compares all fields of all fragments. `retained_tests.rs` changes 44 generated pages (block, flex, grid, table, inline, positioned, floated, scrolled, columns, transforms, perspective, text controls, fieldsets, lists, ellipses, line clamps, top layer, reordered siblings) 12 times each.
- **Still a full layout:** a font, zoom or raster change; any change while the page has anchors, scroll markers or scroll buttons.
- **Never kept:** contents of columns in a fragmented flow, line-clamp and `::first-line` contexts, and a box laid out with overridden styles.
- **Perspective** comes from outside a kept box, so what it sees is worked out again in every layout. Scroll areas include it from the first layout on; `next` had it only after a later transform change. Chromium 147 gives the same 150px for the case in `a_layout_scrolls_to_what_perspective_enlarges`.
- **Measured** with `cargo run --release -p components-gallery -- --frame-times`: every component in both themes on one page, 1280x900, median of 60 frames, layout with its hit map, on a busy Windows machine. The same probe on `next` at b4722f61 and on this branch with that commit merged:

  | One change per frame | Before | Now |
  | --- | --- | --- |
  | type a letter | 68.5 ms | 1.6 ms |
  | another card title | 69.6 ms | 3.8 ms |
  | a text field of another height | 70.7 ms | 3.4 ms |

  The probe used to click and type below the window's edge, so its rows for the switch and for typing measured idle frames. It scrolls to the element now, and fails if a click or a letter has no effect.
- **Verify:** `cargo test -p div-layout --lib retained` (about 45 s), `cargo bench -p div-layout --bench retained`.
- **Gaps:** a box of another height lays out its container's children again, because their percentage basis changed; html, body and nested flex boxes are laid out in several spaces per pass; the hit map is made again as a whole whenever the tree changes (about a third of the 3 ms); kept results take about 8 KB per box.
