# Programs that run for weeks: what grew

26 December 2026.

The caches, queues and node-keyed tables of `divui`, `div-engine`, `div-dom`,
`div-style`, `div-text`, `div-paint`, `div-canvas`, `div-layout` and
`div-geometry` were read for a limit or an owner, and soak tests repeat what
a long-running app does. A closed window's document and the queue of animation
events are in `2026-12-26-hard-leaks.md` and `2026-12-26-hard-runtime.md`.
These grew too:

- **Images named by `url()` in CSS** stayed in the document with their bytes,
  and each URL stayed in a table of the process. The style value counts its
  URL now (`div_style::RasterImage`), so a picture stays as long as any style
  has it, also in an element out of the page or a `ComputedStyle` the app
  keeps. Of the others a document keeps the latest 32, up to 8 MB, so that a
  picture under the pointer is not loaded each time.
- **Changes while no frame is drawn**, as in a minimized window, were noted
  again and again for the same element: for restyles, for layout and for
  images to load.
- **`min()`, `max()` and `clamp()` with a percentage** were looked up one by
  one among all that the program had ever computed. They are hashed now.
- **Pictures that do not decode** were remembered without a limit; now 16,384.
- **The caches of decoded and vector pictures** counted no overhead, so tiny
  pictures could make hundreds of thousands of entries.

`CssImage::Raster` holds a `RasterImage`; `id.into()` makes one from an
`ImageResourceId`, and its `url()` replaces `url_of_image`.

Verify: `cargo test -p divui --features async,http,testing --test soak --test
long_running`, `cargo test -p div-components --test soak`, and `--lib` of
`div-style` (`image_url`), `div-geometry` (`calc`) and `div-dom`
(`image_registry`). `div::testing::retained_sizes` reads the sizes,
`live_documents` the documents.

Named gaps:

- A new value of `min()`, `max()` or `clamp()` with a percentage still stays
  until the program ends, some 200 bytes each: `Length` is a plain copy
  without an owner. The texts of `list-style-type` and counter names stay too.
- A signal, effect or component made in an event handler without a scope lives
  until its window closes or, without a component, until the thread ends.
- A `Document` used without an `App` is not freed while one of its own
  listeners holds it.
- A picture that another window still shows stays in every document that
  showed it by `url()`.
- The native window layers of `div-platform` were not soaked, and neither was
  the C interface.

## Sources

Original work.
