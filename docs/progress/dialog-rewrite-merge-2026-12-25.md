# `dialog.rs` from the specifications, on `next` (25 December 2026)

Pull request #228 replaces `crates/div-engine/src/dialog.rs`. Its file is the
base; these parts of `next` are on top of it:

- `Canvas` and `CanvasText` in the dialog rules, read by `parse_value`
  because the element's `color-scheme` decides them;
- the maximum sizes of `dialog:modal` only in the top layer's sheet, which the
  first dialog adopts with its own;
- the entry order of the top layer (`note_top_layer_entry`), and
  `Engine::note_top_layer_boxes_change` in `top_layer.rs`, which dialogs and
  popovers now share: departed backdrops, the hit-test order and layout;
- the `inert` attribute in `is_inert`, which also sends what is in a scroll
  button to the scroller (`tests/dialog.rs`).

A dialog that is shown again after its `open` attribute was removed keeps its
place in the top layer, as Chromium 147 does (`dialog_wpt.rs`). `next` had put
it on top.

`tests/dialog_oracle.rs` compares every recorded size and margin: the two gaps
the pull request names (`calc()` sizes and scrollbars in fit-content) are
closed on `next`. Six records of the `::backdrop` of a dialog that is not modal
stay open: Chromium reports a computed style there and Div has none.
