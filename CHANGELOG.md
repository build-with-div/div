# Changelog

## Unreleased

- `divui`: the `<dialog>` element's script API on `Element`: `show_modal`,
  `show`, `close`, `request_close`, `return_value` and `set_return_value`
  (RFC 0015 PR 5). Dialogs fire `beforetoggle`, `toggle`, `cancel` and
  `close`, and Escape is a close request for the topmost modal dialog.
- `divui::Event` has two new fields, `old_state` and `new_state`, set for
  `beforetoggle` and `toggle` and empty otherwise. `Event` already had a
  private field, so code outside `divui` could not build it with a struct
  literal; the new fields break no such code.
- **Breaking:** `divui::Error` has a new variant, `InvalidState(&'static
  str)`, for calls the element's state refuses, such as `show()` on an open
  modal dialog. `Error` is not `#[non_exhaustive]`, so an exhaustive `match`
  on it needs a new arm. The text is divui's own.

## 0.2.0 — release candidate

- Converged the Rust framework, headless renderer, C ABI, and Linux runtime on
  the retained pure-Rust Div engine.
- Added a generated typed style schema and compile-time checked `view!` style
  literals; removed supported HTML, CSS-text, and generic string-style paths.
- Added immutable scenes, deterministic lifecycle invalidation, hit testing,
  core controls/editing, typed animation timelines, resources, and retained
  accessibility semantics.
- Added X11 and Wayland operation, OpenGL presentation, software fallback,
  Linux clipboard/IME/event normalization, and AccessKit integration for Rust
  applications.
- Replaced the historical C API with a versioned, panic-contained 84-symbol
  typed ABI and matching headless C examples.
- Added 36 application conformance cases, exact 5,731-render replay, fuzzing,
  sanitizers, Miri, performance/memory gates, and reproducible SDK/package
  tooling.

Final release is blocked on the open qualifications in
`docs/v02/release.md`, including C-owned Linux window parity, retained promoted
animation layers, physical-GPU/AT-SPI runs, and signed dual-architecture
artifacts.
