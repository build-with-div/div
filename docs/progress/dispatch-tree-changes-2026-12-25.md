# Dispatch survives tree changes by listeners (2026-12-25)

- Report (components lane, 07:07Z, an older `next`): `Element::remove()` on a button inside its own click listener made `dispatch_mouse_event` return StaleHandle. No failing test came with it.
- Not reproduced. `divui/tests/dispatch_tree_changes.rs` is kept as a regression test:
  - remove, replace, move, ancestor removal × mousedown, mouseup, click × label span × pre-focused × inside an open modal dialog (96 presses, down/up/move each);
  - the listener disposing the owning reactive scope (`Show` turning false, a `For` row going away) in each mouse event;
  - removal in the focus listener the press fires, and in the blur listener on the previously focused element (removing the button or the blurred element);
  - keyboard clicks (Enter, Space) with removal in keydown, keyup or click.
- All pass on `next` 3178374 (the first matrix) and on this branch. Linux through the kit.
- Status: closed unless the components lane sends a failing case.
