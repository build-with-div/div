# Large pictures, many tiles and promoted boxes (26 December 2026)

Branch `fix/hard-paint`, on `next`. Subsystem: paint (`div-paint`).

- **Rotated or skewed box with `will-change: transform`.** The box is painted into a bitmap without its own transform. The mark for
  that covered everything inside it, so nested transforms were ignored, and the bitmap was as large as the layout boxes, so shadows,
  outlines and glows were cut off. Now the box itself takes the mark, and the bitmap grows by the ink of shadows, outlines, filters
  and nested transforms (`promoted_ink_bounds`). Without such effects the bitmap is the same as before. A box that needs more than 64
  megapixels, or has 3D inside, is drawn directly. The transforms of ancestors that a box was moved out of applied twice in the
  bitmap; they apply once.
- **Pictures drawn very large.** A picture of more than 4 megapixels on the device is resampled only where the canvas can show it,
  in steps of 512 pixels (`visible_part`), and each patch reads only the texels it needs. Patches are kept for the next paints within
  128 MB per thread; a patch that finds no room is not kept. Every pixel of a patch depends only on its row and column, so a part has
  the pixels of the whole. Under a transform that scales, or moves by a part of a pixel, pictures up to 16 megapixels are whole. The same holds for background pictures and border images. Inside a blur or in perspective the visible part
  is not known: the whole picture is made, up to 128 megapixels, and past that Skia samples it.
- **Patterns of very many tiles.** Above 256 tiles a raster background is one image of the visible part, whose pixels come from the
  same rules as each tile's own patch, instead of one patch and one draw per tile. A pattern with `image-rendering: pixelated` whose
  texels are whole device pixels uses one repeating shader, or a copy of the texels if each is one device pixel. Of other patterns
  with that many tiles only the visible tiles are drawn. The pixels are those of one draw per tile, with one exception: where
  rounding added a tile that starts at the very edge of the clip, that tile covered the partly covered pixel there a second time.
  Above 256 tiles it is left out; smaller patterns still paint it. A pixelated pattern rounded on both axes also stays inside its
  painting area above 256 tiles.
- **Small tiles very far down a page.** `axis_tiles` stepped in `f32`, which stands still when a tile is smaller than the distance
  between two numbers there. Past 65,536 steps, or where a step would be lost, the tiles are counted instead, and only those that
  show are listed.

Tests: `picture_tests.rs`, `image_resource/patch.rs`, `visible_part.rs`, `byte_lru.rs`. They compare a part with the whole picture
and many tiles at once with one draw per tile, pixel by pixel, at scales 1, 1.25, 1.5 and 2. The new sampling code was also compared
once with the code it replaces on 60,000 random pictures, places and rules: no pixel differed.

```
cargo test -p div-paint --lib picture_tests
cargo test -p div-paint --lib image_resource::patch
```

Left:

- A large photo as a `background-image` is still reduced without a mip level, unlike the same file in an `img`. Which level Chrome
  picks for a background, and how it samples from it, needs a capture that does not exist yet.
- Pixelated patterns whose texels are not whole device pixels, patterns under a rotation, a scale or a move by a part of a
  pixel, and tiled `repeating-radial-gradient`s still take one draw per visible tile. So do translucent pixelated patterns in a
  rounded clip or with a single row or column of texels: Skia rounds those by another level there.
- Under a transform that scales, a picture of more than 16 megapixels is cut to its visible part, and some of its pixels are then
  taken from the neighbouring row or column of the patch.
- Pixelated patterns of up to 256 tiles with `background-repeat: round` on both axes can still paint past a painting area that is
  smaller than the positioning area.
- Small patterns keep the doubled edge pixel described above.
- Boxes inside a promoted box count their glyphs as inside their line boxes, so the overhang of a slanted letter can still be cut.
