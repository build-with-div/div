# Removed elements give their storage back in every build

25 December 2026. No ABI change.

## The problem

`Engine::remove` released a removed node's arena entry inside `debug_assert!`.
Builds without debug assertions do not evaluate that argument, so in every
release build a removed element, text node or replaced label stayed in the
document's arena for ever, with its style and text. 2,000 rounds of creating and
removing a three-node row left more than 6,000 entries.

Removed nodes also still took part in the scans of the whole arena: the fonts
that choose the document's raster surface, and the search for an anchor by name.

## What changed

**Freeing**

- Removed nodes are released in every build, in constant time each. The old check
  for a double release searched the list of free entries, and scroll-marker groups
  are found through a map in each direction, not by a scan of all groups.
- An entry that the retained layout may still name (hit testing, client geometry,
  scroll boxes) is released when the next layout replaces that one. A node created
  since the last layout is released at once. The entries that wait are never more
  than the nodes of one layout, also in a window that does not lay out for a long
  time.

**What relied on arena order or on ids never being reused**

Each place that keeps a node id, or compares two, was checked:

| Place | Result |
| --- | --- |
| Client rectangles, box transforms, hit-test entries, retained fragments | safe: an id is reused only after they are replaced |
| Paint order of inline boxes split over columns | compared arena indices; now compares tree order |
| Search for an anchor by name | took the first in the arena; now the first in the tree, and only attached nodes |
| Text created for generated content | adopted by arena index, which misses text in a reused entry; now the document returns the nodes it created |
| The registered canvas body of documents without `html` | kept after removal; now forgotten, and only a child of the root counts |
| Scroll-marker groups, which are siblings of their origin | outlived the origin and kept its id; now removed with it |
| Layout and paint memos | safe: they live for one layout or one paint |
| Paint damage | safe: an equal owner is compared by content and bounds |
| Scene layer ids, accessibility ids, listeners, animations | safe: they use handles with a generation |
| Where focus navigation continues after a removal | safe: a test reuses the removed elements' ids elsewhere |
| Queued selector restyles | safe: a reused id at most resolves one element again |

Debug builds already reused ids, so the paint-order fault existed there.

**Decoded images**

The four maps of decoded images and parsed SVG had no limit. Resizing a window
with an SVG background kept one bitmap per size. They are now two caches with
byte budgets for each thread, 128 MiB of images and 8 MiB of parsed SVG, that drop
the least recently used value. A dropped image is decoded again, by the same code,
when it is painted.

The budget covers what recent paints did not use. A value used by the current paint
or the two before it stays even past the budget: every paint uses a page's images in
the same order, so dropping any of them would decode all of them again in every
paint. When a page stops using its images, the cache is back within its budget by the
third paint after.

**A repository check**

`tools/ci/check_debug_assert_side_effects.py` fails when an argument of
`debug_assert!`, `debug_assert_eq!` or `debug_assert_ne!` has a side effect visible in
the source text: it calls a function of ours with a `&mut` parameter, a changing method
of the standard library or a binding declared `mut` (an `FnMut`), advances an iterator
held in a variable, borrows with `&mut`, or assigns.

It reads names, not types, so it misses some changes: those made behind a shared
reference by one of our functions; those of a method of ours named like a reading
method of the standard library (`get`, `map`), unless called on `self` in its own file;
and those of standard library functions it does not list. The other way round, a
reading method of ours that shares its name with a changing one of ours is reported;
the call then moves in front of the assertion. One run has to see every file, because
the names come from the files it reads, so a list of paths is given with
`--files-from` and not as arguments.

## Evidence

These are properties of Div's own storage, so no Chrome capture is involved. The
expected result of every rendering test is the same document built without reuse.

- `crates/div-engine/tests/removed_node_reuse.rs`: 2,000 rounds with a layout every
  round, every seventh round and never; replaced text; three times 2,000 nodes
  removed at once; a document that reused its nodes against a new one, pixel by
  pixel; and inline boxes split over columns, created forwards and backwards.
- With the old `debug_assert!` line put back and debug assertions off, the three
  arena tests fail. With arena order put back, the paint-order test fails.
- Unit tests in `div-dom`, `div-engine` and `div-paint` cover each row above that
  changed, the eviction order, and an evicted SVG decoded again to the same pixels.
- Forty images of 4 MiB each, painted five times, are decoded once each, and three
  recordings of an empty document bring the cache back within its budget. With the
  protection of recent paints taken out, that test and three on the cache fail.
- The repository check reports the old line, and its tests hold it as the negative
  control.

## Verify

```
cargo test -p div-dom -p div-paint -p div-engine
cargo test -p div-engine --test removed_node_reuse --config 'profile.dev.package.div-engine.debug-assertions=false'
python tools/ci/check_debug_assert_side_effects.py
python -m unittest tools.ci.test_check_debug_assert_side_effects
```

The second command compiles the engine as a release build does with regard to
assertions, without optimizing it. `cargo test --release -p div-engine --test
removed_node_reuse` tests the same.

On Windows, rebased on `main` at c6e6bdd: the unit tests of `div-dom`, `div-engine` and
`div-paint` (24, 128 and 295 passed, one ignored as before); `removed_node_reuse` with
and without debug assertions (6 passed each); three `div-paint` test targets, recording
reuse among them (15 passed); and 15 more of the engine's test targets, for canvas,
columns, damage, retained scenes, focus, dialogs and the cascade (88 passed, one ignored
as before). `divui` and `div-ffi` compile. Not run: the other integration tests, the
`div-layout` and `divui` tests, Linux, and an optimized build.

The repository check found nothing in one run over 816 files (23 assertions). That is
its default set without 10 files that were left out by name; the default run over every
file is still to do.

## Gaps

- **Encoded image bytes stay.** A document keeps the bytes of every image it
  registered. Releasing them needs a public API.
- **More than two windows on one thread.** Images stay past the budget for two paints
  after their last use. If three or more windows that together need more than 128 MiB
  paint in turn, and one of them decodes something new, another's images can be dropped
  and decoded again.
- **The arena does not shrink.** Its size is the highest number of nodes that
  existed at once. Freed entries are reused, not returned to the system.
- **Detached and dropped elements stay.** An element that is created or detached
  and never removed keeps its storage until the document ends, as documented.
- **CI does not run the two new commands yet.** The debug test runs with the
  crate's tests; the run without debug assertions and the repository check each
  need a step.
