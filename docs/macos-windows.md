# Windows on macOS

Div opens windows on macOS with the feature `macos`. `desktop` turns on the
runtimes of every system, and each counts only on its own, so an app that
names `desktop` needs no change:

```toml
[dependencies]
divui = { version = "0.2", features = ["desktop", "menu", "dialog"] }
```

**This runtime is new and has not run on a Mac yet.** The
[record](progress/2026-12-26-macos-windows.md) says what was checked and lists
the system calls nobody has watched at work.

## What an app gets

| Part | On macOS |
|---|---|
| Window and event loop | winit, the same code as on Windows and Linux |
| Frames | Software frames, shown by a Core Animation layer in the sRGB color space. `BackendPreference::OpenGl` is an error; `Auto` and `Software` are the same |
| Clipboard | Plain text on the general pasteboard |
| Cursor | Every CSS cursor winit has for macOS |
| Input methods | winit's: marked text becomes a composition, its end a commit. They are off in a password field |
| File dialogs (`dialog`) | The system's open and save panels, as a sheet of the window they belong to |
| Menus (`menu`) | The menu bar at the top of the screen shows the menus of the window that has the focus |
| Dark mode, Reduce motion | Read at the start and followed while the app runs |
| Links, "show in folder" | The user's browser and the Finder, through `/usr/bin/open` |
| App folders | `~/Library/Application Support/<id>/data` and `/config`, and `~/Library/Caches/<id>` |

## The app's own menu

macOS puts a menu with the app's name first. Div fills it in every app, also
without the `menu` feature: About, Services, Hide, Hide Others, Show All and
Quit. The name is the bundle's, or the program's when it runs without a
bundle.

Quit (Command-Q) asks every window to close, as its close button does. If one
of them stays open, for example to ask about unsaved text, the app stays too.

The menus of a window follow behind it:

- `Modifiers::PRIMARY` is Command here and Control elsewhere.
- macOS chooses the item itself when its keys are pressed, so the page sees no
  key event for them.
- Only shortcuts with Command or Control, and the function keys, are given to
  macOS. It shows no other shortcut in the menu; the app still answers to it.
- The bar can hold only menus. An item placed there directly gets a menu of
  its own, and a separator there is left out.

## File dialogs

A panel shows no list of filters. It lets the user choose files with an
extension of any filter, or every file if one filter names none. Of an
extension with a dot in it, such as `tar.gz`, the panel knows the last part.
The title is shown as the message at the top of the panel.

`div_platform::dialog::show` waits for the user and belongs on a thread other
than the main one, while the event loop runs. On the main thread it opens the
panel with a loop of its own.

## What is missing

- Popups, such as a select's list, stay inside their window. A borderless
  window would take the keyboard from its owner.
- The window icon does nothing: macOS takes the icon from the app's bundle.
- Command and Option with the arrow keys, Backspace and Delete do not move or
  delete by word and line yet. Command with A, C, V, X and Z works.
- Control-click is a press of the left button and opens no context menu.
- Quit in the Dock's menu, and logging out, end the app without asking its
  windows.
- The accent color and the blinking speed of the caret are not read.
- A mouse wheel without precise scrolling moves 100/3 pixels per line, the size
  of a line on Windows. Chrome's own value on macOS is not measured.
