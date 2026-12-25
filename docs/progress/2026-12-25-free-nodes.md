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
  for a double release searched the list of free entries.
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
the least recently used value. The newest value always stays, so an image larger
than the budget is still decoded once while it is in use. A dropped image is
decoded again, by the same code, when it is painted.

**A repository check**

`tools/ci/check_debug_assert_side_effects.py` fails when an argument of
`debug_assert!`, `debug_assert_eq!` or `debug_assert_ne!` calls a method that takes
`&mut self`, borrows with `&mut`, or assigns. It reads source text, not types: it
does not see a change made behind a shared reference by one of our functions.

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

On 25 December, on Windows: the unit tests of `div-dom`, `div-engine` and `div-paint`
(24, 124 and 269 passed, one ignored as before), and 11 of the engine's
integration tests, 66 tests, both with and without debug assertions. Not run: the
other integration tests, `div-layout`, `divui`, Linux, and an optimized build.

## Gaps

- **Encoded image bytes stay.** A document keeps the bytes of every image it
  registered. Releasing them needs a public API.
- **The arena does not shrink.** Its size is the highest number of nodes that
  existed at once. Freed entries are reused, not returned to the system.
- **Detached and dropped elements stay.** An element that is created or detached
  and never removed keeps its storage until the document ends, as documented.
- **CI does not run the two new commands yet.** The debug test runs with the
  crate's tests; the run without debug assertions and the repository check each
  need a step.
