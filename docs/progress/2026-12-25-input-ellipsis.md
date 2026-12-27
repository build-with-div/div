# 25 December 2026 — Ellipsis in single-line input

- Clip an unfocused horizontal editor at a shaped grapheme boundary and paint its marker there, without modifying the value, selection, or focused scrolling.
- The pinned Chrome capture supplies the input scanline and the placeholder's inline-end position. Div's placeholder ink starts one pixel to the left of Chrome in this case; there is no exact placeholder paint claim.
- Windows: `cargo test -p divui --features testing --test text_limits` (9 passed); `cargo test -p components-gallery --test card_section` (1 passed). The Card section remains unwired in the main gallery.
- Remaining: general scrollable overflow needs retained untruncated content; this change covers hidden/clip on horizontal single-line editors. No vertical editor or button paint qualification. Needs census: yes.

## Sources

Original work.
