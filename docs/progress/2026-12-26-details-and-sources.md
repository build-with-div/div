# Details, image sources, lazy images and output (27 December 2026)

Owning subsystems: `crates/divui`, `crates/div-engine`, `crates/div-dom` (one size rule). Expected values are recorded from the pinned Chrome 147 on Windows, headless, twice with the same result: `tools/qualification/capture_details_and_sources_oracle.py`, `tests/fidelity/fixtures/details-and-sources-v1`.

- **`details` and `summary`:** Enter, Space and a click open it from the summary and from an element in it, except from a link, a form control or a label. Of the `details` elements with one `name` in a tree, one is open at a time. Every change of `open` queues `toggle`, also from code; a screen reader's Expand and Collapse no longer send `input` and `change`.
- **`srcset`, `sizes` and `picture`:** an `img` takes its file from the first fitting `source`, or from its own `srcset`, by `media`, `type`, density and width. The natural size follows the density; the box is Chrome's to the layout unit at the scales 1, 1.25, 1.5, 2 and 3. A new window size, scale or color scheme chooses again: a file that is shown and dense enough stays, and the old picture stays until the new one is there or has failed.
- **`loading="lazy"`:** an image starts to load when its box is within 1250 CSS pixels above or below, or 625 beside, what can be seen of the page and of each scroller around it.
- **`output`:** value, default value, form owner and form reset. A reset leaves an `output` alone that code gave no value, as Chrome does, so dynamic text in it goes on. `Element::default_value` and `set_default_value` also read and set those of `input` and `textarea`.
- **`<input type="hidden">`** has no box with any style preset and any author style.

Verify: `cargo test -p divui --features async,testing --test details_and_sources_oracle --test picture_changes --test element_pages`, and `cargo test -p divui --lib image_source_set`.

Named gaps:

- An `img` of an SVG file that has a `viewBox` but no size gets no box when it is inline or floats in a container without a fixed width. Chrome fills the line. The line breaker measures the image before it knows the width (`crates/div-layout/src/inline/items_builder.rs`). The recorded cases use `display: block`.
- `Element::focus` on a `details` without a `summary` moves the focus there. In Chrome only its summary line takes the focus, by Tab or a press.
- In Chrome, a change of the display scale alone leaves an image with only `2x`-style densities on its old file, when the scale is emulated. Div chooses again, as the HTML Standard allows.
- `sizes="auto"` does not give an image without a size 300 by 150 pixels, and a new width of the image's box alone does not choose its file again. Chrome does both.
- A `source` with the type of a file Div does not read (WebP, AVIF, BMP, icons) is passed over; Chrome takes it.
