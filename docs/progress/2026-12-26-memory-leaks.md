# Programs that run for weeks: what grew

26 December 2026.

Every cache, queue and node-keyed table of `divui`, `div-engine`, `div-dom`,
`div-style`, `div-text`, `div-paint`, `div-canvas` and `div-layout` was read
for a limit or an owner. These had neither:

- **Images named by `url()` in CSS** stayed in the document, with their bytes,
  and each URL stayed in a table of the process. A document now lets go of an
  image when no style has its URL, once their number doubled (at least 32) or
  8 MB were loaded, and the URL goes with the last document that has it.
- **A closed window's document** stayed when a listener, error handler, media
  query listener, frame callback or resource provider captured it or one of
  its elements. An `App` now drops these callbacks when it ends.
- **Animation events** waited for `drain_animation_events` without a limit.
  The latest 4096 wait now.
- **Changes while no frame is drawn**, as in a minimized window, were noted
  again and again for the same element, for restyles and for layout.
- **Pictures that do not decode** were remembered without a limit; now 1024.
- **The caches of decoded and vector pictures** counted no overhead, so tiny
  pictures could make hundreds of thousands of entries.

Verify: `cargo test -p divui --features async,http,testing --test soak --test
long_running` and `cargo test -p div-components --test soak`.
`div::testing::retained_sizes` reads the sizes, `live_documents` the documents.

Named gaps:

- A signal or effect made outside every scope, as in an event handler, lives
  until the thread ends, and `on_cleanup` there never runs. This is documented.
- A `Document` used without an `App` is not freed while one of its own
  listeners holds it.
- A `ComputedStyle` the application keeps does not keep its images.
- The native window layers of `div-platform` were not soaked.
