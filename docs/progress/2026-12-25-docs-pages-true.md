# Website pages that say what Div does now (25 December 2026)

- The element pages (all but details and select), the elements concept, menus, images, testing, views, about, rendering, roadmap and components pages denied things Div has: labels, form submission, reset and validation, numbered lists, the browser preset, canvas and SVG drawing, dialogs, image loading, stylesheets, context menus. They are written again, and each names what differs from HTML.
- Every Rust sample on the site compiles in a test. `site_pages` (divui) and `site_page` (div-components) compile the files the pages show, and fail when an inline sample is not a part of one. The first run found a sample that didn't compile (`set_resource_provider` without `move`).
- `element_pages` (divui) holds what the pages claim where no comparison with a recorded Chrome does.
- Fixed on the way: an image with its natural size, beside a block, had no box, because the anonymous line around it counted as empty (CSS 2.2, section 9.4.2). `div-layout/src/block.rs`, one condition; test `an_image_beside_a_block_has_a_line_of_its_own`. Needs census: yes.
- `check-guide-examples.mjs` failed since the guides became `#[path]` modules; it reads that form now.
- The pictures are drawn again. Each says whether it has the browser preset.

Claims and their tests, all in `crates/divui/tests` unless named: forms and validation `forms_activation_oracle`, `form_data_oracle`; links `link_focus`; dialogs `dialog_oracle`, `top_layer_paint`, `backdrop_motion`; popovers `popover_oracle`; images `image_element`, `app_services`; pickers and number fields `native_controls_oracle`, `date_fields_oracle`; preset looks `ua_defaults_oracle`; list numbers `list_markers`; textarea text `text_limits`; access keys `access_key_oracle`; attributes `view_attributes`; SVG `inline_svg`, `inline_svg_text`; canvas `canvas_api`; `inert` and the search field `form_extras_oracle`; popups past the window `native_popup_windows`; the rest `element_pages`.

Named gaps, found here and not fixed:
- At a display scale other than 1, date, time and file inputs and `select` get a smaller size: a file input is 253 px wide at 1x, 202.4 at 1.25x and 126.5 at 2x. Owner: fidelity. The input page says so, and `some_controls_shrink_on_a_scaled_display` fails when it is fixed.
- An `<svg width="96" viewBox>` that is a flex item shrinks below 96 px when the row is too narrow (66 px in one case). CSS Flexbox 1, section 4.5 gives it a minimum of 96; not measured in Chrome. Owner: layout.
- `width` and `height` attributes don't size a `video`. Owner: engine.
- `pattern` is not checked, `closedby` and `commandfor` are not read, `<filter>` in SVG draws nothing.

Verified with `next` f347b280 merged in. Windows and Linux: `cargo test -p divui --features async,http,testing,dialog,menu`, `element_pages` 14 passed, `site_pages` 5, `guides` 30, `box_layout_oracle` 2; `image_element` 7 and 1 ignored on Windows, 8 on Linux. Windows only: `inline_svg` 10, div-components `site_page` 2. Before the merge, Windows: div-layout `--lib` 778 passed, 3 ignored. A subset check against f347b280 (css_sizing, css2_floats, css_box, css_display, scale 1): 941 comparisons a side, 916 exact and 25 different on both, no changes. Not run: the Astro build (its packages aren't installed here), whole suites, a census.

Not in this change: the details, select, datalist and dragging pages, which needed engine work first.

## Sources

Original work. CSS 2.2, section 9.4.2.
