# Closed windows and dropped views free what they made

Owning subsystems: `crates/divui` (app, reactive scopes, `view!`), `crates/div-components` (toast, popover).
Layout and paint do not change.

- **A closed window frees its document.** The document owns its listeners, and a listener that holds an element or the
  document owns the document. When an `App` goes away it now ends the document it made: components and effects built in
  a listener, every callback (listeners, media queries, error handlers, animation frames, resource provider), open
  popups and the content of `body`. `App::from_document` leaves the caller's document alone. Cleanups at that time run
  with the document current.
- **A view nobody mounts goes with the scope that built it.** `view!` gives its parentless elements to the current
  scope, and so does a region (`Show`, `For`, `DynChild`). An element taken out with `Element::detach` stays the
  caller's. Built with no scope, in a listener, an unmounted view stays until the window closes; `ViewNode` says so.
- **Dynamic text built with no scope** no longer keeps its document in memory.
- **Toasts** are built in a scope of their own that belongs to the Toaster and ends with the toast. A Toaster that goes
  away takes its toasts along, and a toast raised after that shows nothing instead of panicking. `toast()` chooses
  among the Toasters of the current document; with two windows it could choose the other window's and panic.
- **A modal popover** keeps its own document, so it lets go of the page when its scope ends with no document current.

## Verify

`cargo test -p divui --lib teardown`, `cargo test -p div-components --lib closed_window` and `--lib toast`.

## Left

- A `Document` used without an `App` still needs its listeners removed by hand; `Element::on` says so.
- Not tested: a native window that opens and closes. It drops the same `App`.

## Sources

Original work.
