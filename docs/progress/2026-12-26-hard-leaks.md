# Closed windows and dropped views free what they made

Owning subsystems: `crates/divui` (app, reactive scopes, `view!`), `crates/div-components` (toast, select, menu, menu bar).
Layout and paint do not change.

- **A closed window frees its document.** The document owns its listeners, and a listener that holds an element or the
  document owns the document. When an `App` goes away it now ends the document it made: components and effects built in
  a listener, every callback (listeners, media queries, error handlers, animation frames, form resets, resource
  provider), open popups and the content of `body`. `App::from_document` leaves the caller's document alone. Cleanups
  at that time run with the document current.
- **A view nobody mounts goes with the scope that built it.** `view!` gives its parentless elements to the current
  scope, and so does a region (`Show`, `For`, `DynChild`). An element taken out with `Element::detach`,
  `Node::detach` or `Element::detach_child` stays the caller's. Built with no scope, in a listener, an unmounted view
  stays until the window closes; `ViewNode` says so.
- **Dynamic text built with no scope** no longer keeps its document in memory.
- **Toasts** are built in a scope of their own that belongs to the Toaster and ends with the toast. A Toaster that goes
  away takes its toasts along, and a toast raised after that shows nothing instead of panicking. `toast()` chooses
  among the Toasters of the current document; with two windows it could choose the other window's and panic.
- **A modal popover** lets go of the page when its scope ends with no document current.
- **A select, a menu with a submenu and a menu bar** kept themselves in memory: their state held closures that held the
  state. A menu's entry now goes with its item.
- **Form reset callbacks** of fields that are gone are dropped as new ones come, not only at the next reset.

## Verify

`cargo test -p divui --lib teardown`, `cargo test -p div-components --lib closed_window` and `--lib toast`, and
`cargo test -p components-gallery every_component_goes_with_its_window`, which opens and closes a window for each
component in the gallery.

## Left

- A `Document` used without an `App` still needs its listeners removed by hand; `Element::on` says so.
- An app callback that a component keeps (`on_change`, for example) and that holds the component's own state still keeps
  that state in memory.
- Not tested: a native window that opens and closes. It drops the same `App`.

## Sources

Original work.
