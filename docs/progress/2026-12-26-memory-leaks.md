# Programs that run for weeks: what grew

26 December 2026, finished on 28 December.

The caches, queues and node-keyed tables of `divui`, `div-engine`, `div-dom`,
`div-style`, `div-text`, `div-paint`, `div-canvas`, `div-layout` and
`div-geometry` were read for a limit or an owner, and soak tests repeat what
a long-running app does. A closed window's document and the queue of animation
events are in `2026-12-26-hard-leaks.md` and `2026-12-26-hard-runtime.md`.
These grew too:

- **Images named by `url()` in CSS** stayed in the document with their bytes.
  Now a document looks for them in its styles after one that named an image
  was replaced or went with its element. A picture stays as long as an element
  has it, in the page or out of it: as background, mask or border image, in a
  pseudo-element, in a backdrop or under an animation. Of the others the
  document keeps the latest 32, up to 8 MB, so that a picture under the
  pointer is not loaded each time.
- **Changes while no frame is drawn**, as in a minimized window, were noted
  again and again for the same element: for restyles, for layout and for
  images to load.
- **`min()`, `max()` and `clamp()` with a percentage** were looked up one by
  one among all that the program had ever computed. They are hashed now.
- **Pictures that do not decode** were remembered without a limit; now 16,384.
- **The caches of decoded and vector pictures** counted no overhead, so tiny
  pictures could make hundreds of thousands of entries.

An `Image` that only CSS names has to stay alive in the app while a rule may
show it again, as its documentation says: a document that let go of it asks
for the URL once more. The same holds for the background of a `ComputedStyle`
that the app has kept.

Verify: `cargo test -p divui --features async,http,testing --test soak --test
long_running`, `cargo test -p div-components --test soak`, and `--lib` of
`div-geometry` (`calc`), `div-dom` (`image_registry`, `style_images`,
`layout_changes`), `div-engine` (`pending_restyles`) and `div-paint`
(`image_decoding`). `div::testing::retained_sizes` reads the sizes,
`live_documents` the documents.

Named gaps:

- The text of each `url()` stays until the program ends: some 200 bytes for
  the URL of an `Image`, all of a `data:` URL. A style holds an image by a
  number that is a plain copy, so nothing says when the last one went.
- A new value of `min()`, `max()` or `clamp()` with a percentage stays too,
  some 200 bytes each, for the same reason: `Length` is a plain copy without
  an owner. So do the texts of `list-style-type` and counter names.
- A signal, effect or component made in an event handler without a scope lives
  until its window closes or, without a component, until the thread ends.
- A `Document` used without an `App` is not freed while one of its own
  listeners holds it.
- The native window layers of `div-platform` were not soaked, and neither was
  the C interface.

## Sources

Original work.
