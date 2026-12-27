# Canvas review fixes, 25 December 2026

- A pattern whose image is scaled to nothing, or whose transform cannot be inverted, paints nothing. It painted black.
- Images with a colour profile are converted to sRGB when they are decoded. A PNG with only a neutral `gAMA` stays as it is.
- An SVG `<img>` draws on a canvas as vectors; a pattern repeats it as a bitmap of its natural size, as Chrome does.
- An `<img>` whose `src` names no picture, or one that does not decode, gives `InvalidStateError`; one without a `src` draws nothing.
- `700 2em serif`: a relative font size may follow a numeric weight. Only a relative size updates the document.
- The text caches drop unused entries at each frame. A decoded image keeps its scaled copies, together no larger than the image.
- API: `CanvasImage::from_rgba` replaces the constructor and getter with Skia types; `to_blob` and `to_data_url` take a quality, and `to_blob` hands over a `Blob` with its type.
- Canvas board: losing the selection ends its move, clearing ends what is drawn or typed, and a click that draws nothing keeps the redo history.
- Evidence: `canvas-sources-v1`, captured from the pinned Linux Chrome (sha256 0ba87684…6f08848) without a network, two equal runs. Verify with `cargo test -p divui --features async,testing --test canvas_sources`.
- Named gaps: under a fractional canvas scale Chrome leaves out the row that an SVG image's top edge half covers; `font` takes no angle after `oblique` (`div-style`); JPEG and WebP export; SVG images are limited to what Div's `<img>` shows; an SVG pattern tile of fractional size is rounded up.

Sources: original work, from the HTML Standard and the capture.
