# contextmenu target and keyboard menu facts (engine track, 25 December 2026)

Branch `engine/contextmenu-target`, on top of `engine/link-focus` (32bb5d0).

## Change

- divui sends `contextmenu` to the element under the pointer when it sends it. Before, it went to the click target: the common ancestor of the press and release targets, the same element `auxclick` gets.
- The moment stays per system: with the release on Windows (after `auxclick`), with the press elsewhere.
- The off-Windows moment (with the press) was not captured: the pinned Chrome here is the Windows build.

## Capture

- Script: `tools/qualification/capture_contextmenu_oracle.py`, run in pinned Chrome 147 for Windows, with the page emulated as focused.
- Output: `tests/fidelity/fixtures/contextmenu-v1/chromium-windows.json`.
- Replayed by `divui/tests/contextmenu_oracle.rs`: the 5 mouse scenarios on Windows; an off-Windows test of the same rule at the press passes on Linux.

Mouse, secondary button (Windows):

- `contextmenu` comes with the release, after `pointerup`, `mouseup` and `auxclick`. None comes with the press.
- Its target is the element under the release point. Its `clientX`/`clientY` are the release point, `button` is 2 and `buttons` is 0.
- Press on `a`, release on `b`: `auxclick` goes to `wrap`, the common ancestor, and `contextmenu` goes to `b`.
- `body` with `pointer-events: none`, removed by the `pointerdown` handler:
  - `pointerdown`, `mousedown` and `auxclick` go to `html`;
  - `pointerup`, `mouseup` and `contextmenu` go to `a` (or to `b` when the release is on `b`).

Keyboard (Windows; Div doesn't send `contextmenu` for these keys yet):

- **Shift+F10:** `contextmenu` follows the F10 `keydown`, before any `keyup`.
- **Menu key:** `contextmenu` follows its `keyup`.
- `button` is -1 and `buttons` is 0.
- Target and point:
  - **Focused button** (rect 20,300 160×40): target the button, point (100, 320), the centre of its box.
  - **Focused text field with a caret** (rect 300,300 160×40, monospace, caret after 4 characters): target the field, point (335, 320). That is the caret's x, truncated, and the middle of the line.
  - **Same field with characters 2–6 selected:** point (317, 320), the start of the selection.
  - **Nothing focused:** point (1, 1), and the target is the element at that point (`wrap`).

## Follow-up

Shift+F10 and the menu key could send `contextmenu` with the target and point above.
