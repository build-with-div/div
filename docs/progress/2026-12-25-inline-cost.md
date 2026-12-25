# Inline layout cost, 25 December 2026

Laying out views made of many short texts costs 6 to 15 times less. Every fragment is the same as before.

## What changed

1. `crates/div-layout/benches/text_views.rs`: a code view (60 lines, a span per token, 1,950 inline boxes and text
   nodes), a table of 200 rows by 5 cells, and 200 inline-block labels. Each iteration changes one text and lays the
   retained document out again.
2. Font instances are found by comparing the font description's fields (`div-text/src/font/instance_key.rs`). Before,
   each lookup wrote the description out as text to make its key. The profile put about 38% of the code view's time
   there, so this came before the planned steps.
3. Shaping results are kept in the font collection (`div-text/src/shaping/shape_cache.rs`), keyed by the text, its
   direction, every field of the font description (features, language, sizes, spacing, orientation, device scale) and
   the resolved fonts. Registering or removing a face empties it. It holds about 16 MiB in two generations.
4. Inline items share computed styles behind `Arc`, and line layout borrows its items.
5. A block's inline items are collected and shaped once while `block_layout` runs
   (`div-layout/src/inline/collected_items.rs`), and the primary font metrics of an item's style are looked up once.
   The children of purely inline content are no longer also measured one by one, since that result was replaced.

`InlineItemsData::styles` is now `Vec<Arc<ComputedStyle>>`. No ABI change.

## Numbers

`text_views`, release build, Windows 11, Core i9-12900KF, 64 GB, while other builds ran on the machine. The builds
took turns for seven rounds; each figure is the median of the rounds' estimates in ms, with their range.

| Change one text, then lay out | Before | Step 2 | Steps 3-5, without the metrics and children parts | All |
| --- | --- | --- | --- | --- |
| Code view | 440 (365-519) | 204 (169-247) | 58 (52-73) | 35 (26-41) |
| Table | 266 (235-290) | 145 (140-175) | 58 (44-67) | 42 (37-46) |
| Labels | 127 (113-162) | 78 (72-98) | 11 (10-13) | 8 (7-10) |

This is layout only: restyling, paint and the window are not in it, and it was not compared with Chrome.

## Evidence that nothing moved

- 150 generated documents (nested spans, bidi, CJK, Indic, emoji, floats, inline-blocks, positioned boxes,
  first-letter and first-line, balance, ellipsis, vertical text, multicol, tables, grid, flex, fieldsets; scales 1,
  1.25 and 2), each after three edits and at two widths, gave the same hash of every fragment on main at c6e6bdd40 and
  on this branch: 900 layouts, 282,924 fragments. That comparison ran by hand, from the corpus the next test uses.
- `inline::collected_items_tests` lays 30 such documents out with the caches on and off and compares every value.
  A run over 200 documents compared 170,071 fragments. It fails when the shape cache ignores the description, and a
  second test fails when a style-overriding context shares its items.
- `font::instance_key` checks that two keys are equal exactly when their old text was.

## Verify

```
cargo bench -p div-layout --bench text_views
cargo test -p div-layout --lib inline::collected
cargo test -p div-text --lib -- shape_cache instance_key
```

## Known limits, and what the next step can use

- A system fallback face that the instance cache evicted (over 256 instances) could be made again for a slightly
  different size with the same key, 16.21 and 16.22 px for example. A kept shaping result keeps the first face.
- Every pass still visits every block. In the code view each line is laid out three times: at its min-content width,
  at its max-content width and at its final one. Skipping unchanged subtrees would remove most of what is left.
- Such a cache can be keyed like `pass_cache`'s `SpaceKey` plus `LayoutDocument::context_id`, but it needs a dirty bit
  per node that also covers inherited style, font registration and device scale. The items here live for one pass
  only, because the document may change between passes.
- `Fragment::children` is a `Vec`, so a hit in `pass_cache` copies a whole subtree: about 8% of the code view now.
- Each pass still copies each inline node's style once, because `NodeData::style` is held by value.
