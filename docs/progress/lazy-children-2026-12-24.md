# Lazy `Children` and `#[prop(into)]` (RFC 0003 request 1, part B), 24 December 2026

`view!` passes a component's children as `div::Children`, built when the
component calls `build()`, as RFC 0003 specifies. A compound root provides
context and then builds its parts, which find it. A `children: Children`
prop gives the props struct the lifetime the children borrow (the macro
adds it), so locals used in the children stay usable afterwards. A
`children: Vec<ViewNode>` prop takes them built, at its setter in the
caller's scope, as before.

Two additions the orchestrator approved for the components track's RFC 0003
amendment (parts keep an optional `state` override):

- `#[prop(into)]`, opt-in per prop: the setter takes `impl Into<T>`, so
  `#[prop(optional, into)] state: Option<TabsState>` takes
  `state={tabs.clone()}` and is `None` when left out. It is documented next
  to `optional` in the `component` macro's docs.
- `From<Vec<ViewNode>> for Children<'_>`: the `children` setter always takes
  `impl Into<T>`, so an explicit `children={vec}` still compiles for both
  kinds of children prop.

Changes: `crates/divui/src/children.rs` (new), `lib.rs`, `prelude.rs` and
`view_node.rs`; `crates/div-macros/src/view.rs` (children as `Children`),
`component.rs` (`into`, the children lifetime, a lifetime marker on the
builder) and `lib.rs` (docs); `crates/divui/tests/children.rs` (new, 8).

Verification (Windows, MSVC, through the swarm build kit; this branch on
main with #200 to #204 ahead of it, in queue order):

- Workspace `check --all-targets`: clean.
- `children` 8 passed; `context` 13 and `component_scope` 1 still pass;
  `div-macros` lib 61 passed (2 new).
- `divui` (features `testing` and `windows`), `div-components` and
  `div-macros` lib and tests: 590 passed in 82 binaries, none failed.
- `div-components` and `div-components-render`: 36 passed in 5 binaries.
- `divui` doctests: 16 passed.
- The 14 committed behavior traces (`traces-v1.json`) replayed offline
  against a debug `div-components-render` from this tree, with the
  committed Chromium side: 13 of 14 the same, and every row's status and
  differences identical to the committed evidence. `tabs-tab-out` is the
  difference already recorded (focus after Shift+Tab: Chromium `body`,
  Div `tabs-content#0`).
- rustfmt 1.8.0 (`--check`, edition 2021) on the eight changed Rust
  files: clean.
- `site/showcase`, a separate workspace that CI checks, was not compiled
  here: a dependency is not in the offline cache. Its one component takes
  `Vec<ViewNode>` children, the case the tests cover.
