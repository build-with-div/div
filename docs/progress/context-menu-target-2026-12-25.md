# Context Menu on the engine's contextmenu target (components, 25 December 2026)

- **What changed:** with engine/contextmenu-target (db4f35e, merged into this branch), Div sends `contextmenu` to the element under the release point, as pinned Chrome 147 on Windows does. The Context Menu therefore drops its workaround, which moved the open menu on a secondary press inside the area's box. A press outside now just closes the menu, and the following `contextmenu` on the area opens it at the new point.
- **Keyboard:** now follows the engine lane's measurements of Chrome (`docs/progress/contextmenu-target-2026-12-25.md` on that branch), no longer my guess:
  - the point is the centre of the focused element's border box;
  - Shift+F10 opens on its keydown and the context menu key on its keyup.
- **Remaining gap:** for a focused text field Chrome uses the caret's x and the middle of the line; the component uses the field's centre.
- **Tests:** the keyboard test now checks the centre point and that the menu key waits for its keyup. The second-secondary-click test now passes on the engine's target; without the workaround it failed on the old engine.
- **Verification:**
  - `div.py cargo --windows gallery-nav test -p div-components --lib`: 193 passed;
  - `test -p components-gallery`: 9 passed.
- **Depends on:** engine/contextmenu-target, and through it engine/link-focus.
- **Needs census:** no.
