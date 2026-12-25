# Incremental layout (25 December 2026)

Branch `engine/incremental-layout`, from `next`. Fast-mode record. Original work.

- **What it does:** `div_layout::LayoutCache` keeps every box's results (fragments by constraint space, intrinsic sizes, facts about its subtree) from one layout to the next. A small change lays out the changed box and its ancestors; every other box returns its kept fragment.
- **What changed** is found by the DOM itself (`div-dom/src/layout_changes.rs`): the node arena keeps a copy of a node from before its first mutable access after a layout, and the next layout compares. Every field of a node is named there, so a new one does not compile until it is placed. A document field that layout reads must report its own changes (the top layer does).
- **What a change drops:** the node and its ancestors; the whole subtree if descendants can read the change (display, text, fonts, direction, ...) or if it is inside columns; otherwise also the node's children.
- **Fragment trees share their children** (`fragment_children.rs`): a list is copied only when it is changed. The passes over a finished tree look first and copy only the lists on the way to a change (`fragment_changes.rs`).
- **A layout with no changed input** returns the last tree, and the hit map is kept with it. Typing in a text field is such a layout: its value is painted, not laid out.
- **The checker** (`retained_check.rs`, feature `check-retained-layout`, on in the tests of div-layout and div-engine) lays every result out again with nothing kept and compares all fields of all fragments. `retained_tests.rs` changes 44 generated pages (block, flex, grid, table, inline, positioned, floated, scrolled, columns, transforms, top layer) 12 times each.
- **Still a full layout:** a font, zoom or raster change; any change while the page has anchors, scroll markers or scroll buttons.
- **Never kept:** contents of columns in a fragmented flow, line-clamp and `::first-line` contexts, and a box laid out with overridden styles.
