# New projects look like a web page (25 December 2026)

- The templates of `div new` set a style preset: `StylePreset::BROWSER` in `minimal` and `default`, `div_components::PRESET` in `shadcn`. Each has a style sheet with `:hover` and `:focus-visible`
  (`src/app.css`; in `minimal` a block in `main.rs`). `minimal` and `default` follow the system's light or dark setting; `shadcn` has its switch, which puts `.dark` on the document element, so the
  page's colors and scroll bars change with it.
- `shadcn`: tasks can be removed, "Add" is off while the field is blank, and a task added in the dark is built with the dark theme (before, it took the light one).
- New projects name the commit that the CLI was built from (`rev`), not branch `main`. `build.rs` asks Git; `DIV_CLI_COMMIT` overrides it; without either, `branch = "main"` as before. `div --version` prints it.
- The `todo` and `dashboard` examples are written anew, with style sheets, light and dark, and tests.
- Engine: when the system changes between light and dark while a page is open, elements whose `color-scheme` allows both now restyle. Before, `light-dark()`, the system colors and the browser's
  own look kept the old scheme until something else restyled the element. No census page changes the setting while it is open.
- Engine: a new color, fill, stroke, shadow, line, emphasis or `visibility` of text shows in the next frame. A text fragment keeps the style that layout gave it, and a change of these properties
  alone asked only for a new paint, so at `next` fab3c36b plain text kept its old color (a page after `.dark`, a button's label after `:hover`). Such a change now runs the incremental layout of the
  changed elements; everything else that only paints still does. Painting text in the current style without a layout would be faster; that is left for later work on speed.
- Components: a tab clicked with the mouse shows no focus ring. The trigger called `focus()` in its `mousedown` handler, which counts as a script's focus and matched `:focus-visible` when nothing had the
  focus before. Now the press itself focuses it, as pinned Chromium does for a button (`click-focus-v1`: focused after the press, not `:focus-visible`). Test: `tabs_focus_ring`.

## Evidence

`tools/qualification/capture_color_scheme_change_oracle.py` recorded `tests/fidelity/fixtures/color-scheme-change-v1` from Chrome 147.0.7727.50 on Linux, two equal runs: five `color-scheme`s of the
root, 18 elements, four settings in a row. Test: `color_scheme_change_oracle` (divui); on Windows it expects the button face that `ua-defaults-v1` recorded there.
`text_paint_change` (divui) compares eight text properties, own and inherited, in four kinds of box with a page that had them from the start; `text_paint_layout` (div-engine) counts the layouts.
The templates, both examples and their dark looks were looked at in headless pictures on Windows.

## Verify

`cargo test -p div-cli -p todo -p dashboard`, `cargo test -p div-engine --test text_paint_layout`,
`cargo test -p divui --features async,http,testing --test color_scheme_change_oracle --test text_paint_change`, and `tools/framework/check_cli_template.py` for the templates.

## Named gaps

- The `shadcn` template builds its page again when the theme changes, because the components read the theme when they are built. Measured: after Space on the switch nothing has the focus, so a keyboard user starts again from the top. Owner: components.
  Closed by the merge of `2026-12-25-theme-by-custom-properties.md`: the switch only changes the class `dark`, and the page is not built again.
- The components take their colors from Rust (`Theme`), so a color changed in `app.css` changes the page and the template's own classes, not the components. Owner: components.
  Closed by the same merge: the components read the custom properties.
- A project made by a CLI built from a commit that isn't on GitHub can't resolve its dependencies; `div new` says so and names `--framework-path`.

## Sources

Original work. CSS Color Adjustment 1, section 2.2; CSS Color 5, `light-dark()`; CSS Color 4, section 3; CSS Text Decoration 4.
