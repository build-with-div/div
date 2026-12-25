# Root and dialog: top layer, backdrop, html offsets (24 December 2026)

Branch `engine/root-and-dialog`, from `next`. Fast-mode record.

- **Top layer paint** (`div-paint/src/top_layer.rs`, `div-dom/src/top_layer.rs`): the page is painted without its top-layer elements. Then each one is painted bottom to top, its `::backdrop` over the viewport first, without its ancestors' clip, opacity or transform.
- **`::backdrop`** (`div-engine/src/top_layer.rs`, `divui/src/backdrop.rs`):
  - user agent style: `display: block; position: fixed; inset: 0`, plus `rgba(0, 0, 0, 0.1)` for a dialog;
  - authors set it with `Element::set_backdrop_style` and read it with `Element::backdrop_style`;
  - a press on the backdrop targets its element.
- **Modal max size:** `dialog:modal` gets `max-width`/`max-height: calc(100% - 6px - 2em)` from a new user agent sheet. `dialog.rs` gains one added line.
- **Root and events:**
  - a press below `html`'s box, or with only inert content under it, targets `html`;
  - the viewport refuses children, attributes, classes and style;
  - `click` goes to the press and release targets' nearest common ancestor;
  - `html`'s offset size is its own border box;
  - `getComputedStyle` reports the computed overflow pair.
- **Verified** (focused tests, Windows, `div.py cargo root test`):
  - `div-engine --test dialog_oracle`: 3/3; max size and backdrop now match field by field;
  - divui `dialog_wpt` 32/32, `dialog_oracle`, lib `dialog_oracle` 5/5, `document_root_oracle` 8/8, `pointer_events_oracle`, `focus_fixup_oracle`, `offset_metrics_oracle`, `overflow_computed`, `top_layer_paint`.
  - Closed rows: `click_inert` and `nested` replayed, the calc pending fields, the root-press pending row, and `click-common-ancestor`.
- **`rem`** follows `html`'s font size, not the viewport's (`crates/divui/tests/root_font_rem.rs`: it computed 8px where 10px is right).
- **Backdrop geometry:** a backdrop's `top`/`left`/`width`/`height` place it in the viewport, for both paint and hit testing.
- **Porter:** `tools/wpt/port_wpt.py` cascades each `::backdrop` rule onto the modal dialogs its selector matches, and emits `doc.set_backdrop_literal`. Only rules it can't carry are listed in `backdrop_rules_dropped`. `python -m unittest tools.wpt.test_dialog_porter`: 24 passed, 1 skipped.
- **Subset `html_dialog` at e0a7a1bc** (SUBSET CHECK, NOT A CENSUS RESULT): 51 better, 15 now exact, 50 worse, 6 lost exact.
  - The losses are pages that style `::backdrop`: their fixtures dropped those rules, and Div now draws the default backdrop.
  - The porter change fixes that, but the fixtures (`wpt_html_dialog/part_*.rs`) still have to be regenerated with `CHROMIUM_WPT_ROOT` and the pinned Acorn. This machine has neither.
  - `css_overflow`: no change.
- **Named gaps (follow-ups):**
  - `SCROLLBAR_FIT` (a shrink-to-fit abspos box doesn't widen for its auto scrollbar; tall modal dialog 15px narrower);
  - non-modal backdrop computed style;
  - `::backdrop` in style sheets (only the API sets it);
  - a top-layer element inside a transformed ancestor still uses that ancestor as its containing block;
  - top layer under a scrolled viewport is untested;
  - stacking order after removing `open` (d10/d11);
  - offsets when `html`/`body` are positioned;
  - caret reveal, hover after a DOM change, `scrollend`.
