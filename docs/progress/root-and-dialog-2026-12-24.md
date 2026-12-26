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
- **Verified** (focused tests, Windows, `cargo test`):
  - `div-engine --test dialog_oracle`: 3/3; max size and backdrop now match field by field;
  - divui `dialog_wpt` 32/32, `dialog_oracle`, lib `dialog_oracle` 5/5, `document_root_oracle` 8/8, `pointer_events_oracle`, `focus_fixup_oracle`, `offset_metrics_oracle`, `overflow_computed`, `top_layer_paint`.
  - Closed rows: `click_inert` and `nested` replayed, the calc pending fields, the root-press pending row, and `click-common-ancestor`.
- **`rem`** follows `html`'s font size, not the viewport's (`crates/divui/tests/root_font_rem.rs`: it computed 8px where 10px is right).
- **Backdrop geometry:** a backdrop's `top`/`left`/`width`/`height` place it in the viewport, for both paint and hit testing.
- **Porter:** `tools/wpt/port_wpt.py` cascades each `::backdrop` rule onto the modal dialogs its selector matches, and emits `doc.set_backdrop_literal`. Only rules it can't carry are listed in `backdrop_rules_dropped`. `python -m unittest tools.wpt.test_dialog_porter`: 24 passed, 1 skipped.
- **Subset `html_dialog` at e0a7a1bc** (SUBSET CHECK, NOT A CENSUS RESULT): 51 better, 15 now exact, 50 worse, 6 lost exact.
  - The losses are pages that style `::backdrop`: their fixtures dropped those rules, and Div now draws the default backdrop.
  - The porter change fixes that, but the fixtures (`wpt_html_dialog/part_*.rs`) still have to be regenerated with `CHROMIUM_WPT_ROOT` and the pinned Acorn, which were not available for this change.
  - `css_overflow`: no change.
- **Named gaps (follow-ups):**
  - non-modal backdrop computed style;
  - top layer under a scrolled viewport is untested;
  - stacking order after removing `open` (d10/d11);
  - offsets when `html`/`body` are positioned;
  - caret reveal, hover after a DOM change, `scrollend`.

## 2026-12-25 follow-ups

- **SCROLLBAR_FIT closed.**
  - `crates/div-layout/src/out_of_flow.rs`: when an abspos box sized by its content (`auto` or a content keyword width, horizontal writing mode) gets an auto scrollbar, it is laid out again with that scrollbar added to its intrinsic widths, as pinned Chrome does.
  - `div-engine --test dialog_oracle`: 3/3, with the pin removed. The tall modal dialog now matches field by field at 480 and 800.
  - `div-layout --lib out_of_flow` 13/13, `scrollbar` 1/1.
- **Backdrop at device scale:** an author-placed backdrop is scaled by the root zoom for paint and hit testing. `top_layer_paint` passes 3/3 with the new 2x case.
- **Fixtures:** `html_dialog` was regenerated on a runner (temporary branch `engine/port-dialog-tmp`). Only `set_backdrop_literal` lines were added.
- **Subset `html_dialog`, base 4868b68, head 25ac6ba** (SUBSET CHECK, NOT A CENSUS RESULT): 67 better, 118 now exact, 12 worse, 1 lost exact, 4 new errors.
  - The errors are one page whose `::backdrop` sets `content`. The porter now lists it as uncarried.
  - Most of the worse cases are at scales other than 1, and come from the device-scale bug fixed here.
- **Top-layer containing block:** `crates/div-layout/src/out_of_flow.rs::held_by`. A top-layer box is held only by the root, at every one of the 15 places where a flex, grid, fieldset or block container captures out-of-flow boxes.
  - `divui --test top_layer_containing_block`: a modal dialog inside a transformed, clipped box is centred in the viewport and painted there. The test fails without the change.
  - `div-layout --lib`: 763/763.
- **Subset `html_dialog`, base 4868b68, head 1b95731** (SUBSET CHECK, NOT A CENSUS RESULT): 62 better, 131 now exact, 6 worse, 1 lost exact, no errors.
  - Five of the six worse are the containing-block family that this change addresses.
  - The sixth is `modal-dialog-backdrop-opacity-ref` at 2x (91736 → 92632), not yet explained.
- **`::backdrop` in style sheets.**
  - `div_style::selector::Selector` gains `pseudo_element: Option<PseudoElement>`. Its only variant so far is `Backdrop`.
  - The `stylesheet!` parser accepts a final `::backdrop`, including on its own (it then originates from any element). Any other pseudo-element is still an error, and so is one inside `:is()`, `:not()`, `:where()` or `:has()`.
  - A pseudo-element counts as a type selector for specificity.
  - The engine never matches these rules against elements. Each top-layer element's backdrop cascades them: author normal rules, then important ones, in layer, specificity and order. `set_backdrop_style` comes last, like a `style` attribute.
  - Gap: `revert` and `revert-layer` aren't rolled back in a backdrop rule.
  - Tests:
    - `divui --test backdrop_stylesheet`: 3/3;
    - `div-style --lib selector_parser`: 8/8;
    - `div-macros`: all pass;
    - `cascade_oracle`, `dialog_wpt` and `top_layer_paint` pass;
    - provenance: 0 errors.
- **Subset `html_dialog` against `next` 9c7a4d8, head 8d75b4d** (SUBSET CHECK, NOT A CENSUS RESULT): 19 better, 81 now exact, nothing worse.
  - Against 4868b68 two pages are still worse, and both already differ in `next`:
    - `fixed-position-child-with-fo-ancestor`: an SVG `foreignObject` ancestor, laid out by a path that `held_by` doesn't cover yet;
    - `modal-dialog-backdrop-opacity-ref`, which has no dialog.
- **Fixed and sticky inside the top layer:** `crates/div-paint/src/top_layer.rs` paints each layer's own nodes wherever layout put them. A `position: fixed` child of a modal dialog is held by the root, and is now painted above the backdrop, not with the page. `divui --test top_layer_positioned` passes 2/2: the fixed case failed before, and the sticky case already worked.
