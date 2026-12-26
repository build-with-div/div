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
- Verify: `cargo test -p divui --features async,http,testing,dialog,menu --test guides --test site_pages`.
- Gaps: no template shows how to find `assets` at run time; `TestApp::mount`
  cannot take a view with a task that never ends; `div::menu::Modifiers` and
  the prelude's `Modifiers` are two types.

## Sources

Original work.
