# Guide, cookbook and service pages read as a newcomer (26 December 2026)

The cookbook, the guides and the app service pages were followed step by step
and compared with the interfaces in `crates/divui` and `crates/div-cli`.

- Recipes import `TestApp` under `#[cfg(test)]`, so one pasted into an app
  builds without the `testing` feature.
- New pages: drag and drop, troubleshooting. New recipes: drop files, shipped
  files. The link recipe now tests the click.
- Corrected: `div build` fails on a missing licence text; `testing` has to come
  from the same source as the app's `divui`; what input helpers wait for;
  defaults of the HTTP client; arguments of `WindowHandle` methods.
- A second reading corrected the steps for pasting a recipe, the quoted error
  messages, the licence text that only warns, and the limits of file drops on
  Linux; Div draws no picture under the pointer during a drag.
- Every recipe but the snapshot test also compiles outside a test build,
  without the `testing` feature.
- Verify: `cargo test -p divui --features async,http,testing,dialog,menu --test guides --test site_pages`.
- Gaps: no template shows how to find `assets` at run time; `TestApp::mount`
  cannot take a view with a task that never ends; `div::menu::Modifiers` and
  the prelude's `Modifiers` are two types.

## Sources

Original work.
