# Inline layout cost, 25 December 2026

Laying out views made of many short texts costs 7 to 19 times less. No fragment differed from main in the comparisons below.

## What changed

1. `crates/div-layout/benches/text_views.rs`: a code view (60 lines, a span per token: 975 inline boxes and 975 text
   nodes, so half of the 1,900 inline boxes the plan asked for), a table of 200 rows by 5 cells, and 200 inline-block labels. Each iteration changes one text and lays the
   retained document out again.
2. Font instances are found by comparing the font description's fields (`div-text/src/font/instance_key.rs`). Before,
   each lookup wrote the description out as text to make its key. The profile put about 38% of the code view's time
   there, so this came before the planned steps.
3. Shaping results are kept in the font collection (`div-text/src/shaping/shape_cache.rs`), keyed by the text, its
   direction, every field of the font description (features, language, sizes, spacing, orientation, device scale) and
   the resolved fonts. Registering or removing a face empties it. It has two bounds, each split over two generations:
   about 16 MiB of results, and 256 distinct fonts. The fonts are not in the 16 MiB; the collection's instance cache
   holds up to 256 of its own. On Windows, a text shaped at 2,000 sizes makes 3,918 fonts, and 256 are alive at the end.
4. Inline items share computed styles behind `Arc`, and line layout borrows its items.
5. A block's inline items are collected and shaped once while `block_layout` runs
   (`div-layout/src/inline/collected_items.rs`), and the primary font metrics of an item's style are looked up once.
   The children of purely inline content are no longer also measured one by one, since that result was replaced.
6. `Document::identity` is a number no other document has. The kept items and the flex memo (`pass_cache.rs`) use it.
   They used the document's address, which the short-lived documents made for text directly in a table row share:
   before this was fixed on the branch, every such cell showed the first cell's text.

`InlineItemsData::styles` is now `Vec<Arc<ComputedStyle>>`. No ABI change.

## Numbers

`text_views`, release build, Windows 11, Core i9-12900KF, 64 GB, while other builds ran on the machine. Before is main at
c6e6bdd40 with only the benchmark added; after is this branch at 146e7c724. The builds took turns for seven rounds; each
figure is the median of the rounds' estimates in ms, with their range.

| Change one text, then lay out | Before | After |
| --- | --- | --- |
| Code view | 524 (484-596) | 38 (34-46) |
| Table | 338 (275-416) | 48 (43-51) |
| Labels | 183 (160-287) | 9 (8-11) |

An earlier run timed the steps apart, with builds made before the branch was rebased onto c6e6bdd40 and before the
fixes for fonts and for text in table rows. For the code view, table and labels it gave 440, 266 and 127 before, 204, 145
and 78 with step 2, 58, 58 and 11 with steps 3 to 5 less the metrics and children parts, and 35, 42 and 8 with all.

This is layout only: restyling, paint and the window are not in it, and it was not compared with Chrome.

## Evidence that nothing moved

- 150 generated documents (text directly in table rows, nested spans, bidi, CJK, Indic, emoji, floats, inline-blocks, positioned boxes,
  first-letter and first-line, balance, ellipsis, vertical text, multicol, tables, grid, flex, fieldsets; scales 1,
  1.25 and 2), each as made and after each of three edits, at two widths, gave the same hashes on main at c6e6bdd40 and
  on this branch at 146e7c724: 1,200 layouts, 367,598 fragments. That comparison ran by hand, from the corpus the next
  test uses.
- `inline::collected_items_tests` makes 30 such documents twice. One keeps its caches through every edit. The other is
  laid out without the shape cache, without the kept items and metrics, and with the children of inline content
  measured one by one. Every value is compared, and each layout after an edit must start with kept shapes and reuse
  more than it shapes. Steps 2 and 4 have no switch; the comparison with main covers them.
- Other tests there fail when a style-overriding context shares its items, and when text directly in a table row gets
  another row's items. That last one and the corpus test both fail with the address as the key.
- `shaping::shape_cache` checks the bound on fonts; it fails without it.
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
