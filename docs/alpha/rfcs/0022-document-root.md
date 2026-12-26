# RFC 0022: the document's `html` and `body` elements

Status: proposed with S6c (fidelity track). The framework track reviews the
`divui` API and the engine track reviews its use of the engine. RFC 0004's
amendment (making `StylePreset::BROWSER` the default) names this change as
one of its prerequisites and refers to this note for its migration cost.

## Problem

A `divui` document has no `html` or `body` element. `Document::body()`
returns the engine's root, the viewport itself: a box exactly as large as
the window, with no margin. So the browser preset's `html, body` and
`body { margin: 8px }` rules match nothing, and pages and packages ported
to Div lay out against a body that Chromium never has. The engine already
supports real `html` and `body` elements under the viewport (census pages
use them), but `divui` does not build them.

## Proposal

Every `divui` document is made the way the HTML Standard's documents are:
an `html` element under the viewport, holding a `body` element.

- `Document::body()` returns that `body`. Under `StylePreset::BROWSER` it
  has the sheet's 8px margin; under `NONE` it has none. Either way it is a
  block box as tall as its content, not as tall as the viewport.
- The new `Document::document_element()` returns the `html` element. It is
  also the document's scrolling element (CSSOM View
  `document.scrollingElement`): `scroll_to`, `scroll_by`, `scroll_left`,
  `scroll_top`, `scroll_metrics`, `smooth_scroll_to` and
  `settle_scroll_snap` on it act on the viewport. Its `client_width` and
  `client_height` are the viewport's, as in Chromium.
- The two elements stay where the document put them: `Element::create`
  still refuses `html` and `body`, and moving, detaching or removing either
  fails with the engine's `RootRemoval` error, as do `html.set_text` and
  `html.remove_all_children` (which would remove `body`; the second removes
  nothing then). `html.parent()` is `None`, as DOM's `parentElement` is.
  `clone_subtree` refuses `html`, `body` and the viewport, because a copy
  would be a second `html` or `body`, which layout and paint would take for
  the document's own. DOM's `cloneNode` allows it; this is the same
  deliberate difference as `Element::create` refusing the two names.
- The new `Document::on`, `Document::on_capture` and `Document::on_with`
  listen on the document itself (DOM `document.addEventListener`). The
  viewport stands for the document and the window: events bubble from
  `html` to it, and the document's own events, such as the viewport's
  `scroll`, are dispatched to it. Before S6c, listeners on `body()` heard
  these; they now go on the document, and `body()`'s documentation says so.
  Such a listener's current target is the viewport, an `Element` with no
  local name. It refuses `set_text` and `remove_all_children` (which would
  remove `html`), but appending to it or styling it is not refused yet; a
  follow-up refuses changes to it as `html` and `body` refuse moves.
- With nothing focused, and after `blur()`, key events target `body`
  (Chromium 147 in `keyboard-scroll-v1` and `focus-navigation-v1`) and
  bubble to `html` and the document. Wheel and touch listeners on the
  document, `html` or `body` default to passive, as Chromium's
  `IsTopLevelNode` makes them.
- `offset_parent` returns `body` where the engine names the viewport and
  the element is inside `body` (CSSOM View's ancestor walk stops at
  `body`); an element under `html` but outside `body`, `html` and `body`
  have none; `body`'s `offset_left` and `offset_top` are 0 (CSSOM
  View).
- A document made over a shared engine (`Document::from_shared_engine`,
  the C API's) has the same `html` and `body`, with the same guards (see
  "The C API" below).

```rust
let document = Document::new(640, 360)?;
document.set_style_preset(StylePreset::BROWSER)?;
document.body().append_child(&content)?;        // as before
document.document_element().scroll_to(0.0, 300.0)?; // scrolls the page
```

`tests/fidelity/fixtures/document-root-v1` records pinned Chromium 147's
geometry of `html` and `body` at a 640x360 viewport;
`crates/divui/tests/document_root_oracle.rs` compares a Div document to it.

## Affected tracks

- **Framework** (`divui`, owner of the API): `body()` is no longer
  viewport-sized. That is a public behaviour change: code that sized
  children with `100%` of the body's height, read the body's geometry as the
  window's, or scrolled the page through `body()` must use
  `document_element()` or viewport units instead.
- **Components** and the **samples**: no change. Nothing under
  `components/`, `crates/div-components`, `examples/rust` or the samples
  calls `body()` for geometry; their full-window children use `100vh`.
- **Engine**: no engine change is needed. The engine's own handling of
  `html` (its client and scroll sizes, overflow and writing-mode
  propagation, resize observation) is used as it is. One engine gap is
  recorded in the oracle test, `html-offset-size`: the engine reports the
  `html` element's offset size as the viewport's, where Chromium reports
  `html`'s own box. The resize-observer gap `root-block-size` closes: the
  observed `html` now has Chromium's block sizes. Hit testing is unchanged:
  a point on the viewport below `html`'s box hits the viewport, so such
  events target the document where Chromium targets `html` (gap
  `empty-space-target`, to close in `divui` with a new pointer oracle case).
- **Not measured yet**: the S6c oracle's pages use the default `html` and
  `body` (one with `body { margin: 0 }`). Offsets of `body`'s descendants
  when `html` has a margin, border or padding, or when `body` or `html` is
  positioned, are not measured (gap `root-offsets-unmeasured`); the engine
  treats a positioned `body` as a padding-edge origin and returns a
  positioned `html` as an offset parent, where CSSOM View stops at `body`.
  An oracle case comes first, then the engine fix with `html-offset-size`.
- **Census and coverage**: unaffected. `pixel-compare` and the WPT porter
  build on `div-engine` and `div-dom`, not on `divui`.

## Migration

One PR (S6c) makes the change and migrates every in-repo caller that relied
on the old root: `divui`'s tests and examples that scrolled the page or read
the window's size through `body()` now use `document_element()`, and tests
whose expectations were the viewport's are re-derived from Chromium where an
oracle exists. `main` stays green because the change and its migration land
together. The C API's root moved in a second PR (below).

## The C API

Amendment, 24 December 2026, closing gap `c-api-document-root`.

**Problem.** After S6c, documents made through the C API (`div-ffi`) kept
the viewport as their root, so C programs got neither `html` and `body` nor
the browser preset's body margin, and behaved unlike Rust documents.

**Proposal.**
- `Document::from_shared_engine` builds `html` and `body` as a native
  document does, through one shared function; a second document over the
  same engine finds and keeps them. It now returns a `Result`. The
  shared-engine exceptions in the guards, `Element::parent` and
  `offset_parent` are gone.
- `divui_document_root` keeps its symbol and signature and now writes
  `body`, where content goes, as Rust's `Document::body()`. This changes
  what a frozen v0.2 function returns, as S6c changed `body()`: calls on
  that element now act on `body`, not the viewport. Overflow and the other
  styles that applied to the viewport, scroll metrics, integer client and
  scroll dimensions, and the scroll methods all read or change `body`, and
  content appended to it sits in an auto-height `body` instead of a
  viewport-sized root, so a child with a percentage height resolves against
  `body`. A target or current target compared with its handle is `body`
  where a key event with nothing focused lands, as in Rust.
- New `divui_document_element` writes `html`, the scrolling element, as
  Rust's `Document::document_element()`: the page's overflow, scroll
  position and client and scroll sizes are read and set there. It adds a
  symbol and no structure, so the ABI version is unchanged.
- The C API keeps one `html` and one `body` as the Rust API does. Before,
  several C functions called the engine directly, which was harmless while
  a C document had no `html` or `body`. Now `divui_element_remove`,
  `divui_element_set_text`, `divui_element_remove_all_children` and
  `divui_element_clone_subtree_v1` apply `divui`'s guards and refuse with
  `DIVUI_ERROR_INVALID_STATE` where the Rust methods refuse, and
  `divui_element_create` refuses `DIVUI_ELEMENT_HTML` and
  `DIVUI_ELEMENT_BODY` with `DIVUI_ERROR_INVALID_ARGUMENT`, as
  `Element::create` refuses the two names. The enum values stay in the
  frozen header.
- Scroll calls on `html` act on the viewport, as `divui`'s scroll methods
  do: `divui_element_get_scroll_metrics_v1`, `divui_element_scroll_to`,
  `divui_element_get_scroll_offset`, `divui_element_smooth_scroll_to_v1`
  and `divui_element_settle_scroll_snap_with_easing_v1`.
- `divui_element_parent_v1` returns NULL for `html`, as `Element::parent`
  does: the viewport above it stands for the document and is not handed
  out.
- The style preset is unchanged: C documents keep `StylePreset::NONE`, so
  `body` has no margin unless the program sets one.
- The C API gets no document-level listener in this change. A listener on
  the root used to hear three things that a listener on `body` does not:
  the viewport's `scroll` event, events that bubble past `html`, and
  pointer events on the viewport below `html`'s box, which target the
  document (gap `empty-space-target`). That is the new gap
  `c-api-document-listeners`, owned by the C API. No C program in the
  repository relies on any of the three. Keys still target `body` when
  nothing has focus.

**Affected tracks.** Framework (the C API) and fidelity; engine unchanged.

**Migration.** The same PR moves every C example and `div-ffi` test that
styled or scrolled the root, or read the window's size through it, to
`divui_document_element`, with each assertion unchanged; callers that only
append to the root need no change.
