# Windows on macOS

Div opens windows on macOS with the feature `macos`. `desktop` turns on the
runtimes of every system, and each counts only on its own, so an app that
names `desktop` needs no change. Nothing of Div is on crates.io; `div new` writes
the dependency, with the version of your `div` command:

```toml
[dependencies]
divui = { git = "https://github.com/build-with-div/div", tag = "v0.1.0-alpha.1", features = ["desktop", "menu", "dialog"] }
```

**The window runtime is experimental.** On a virtual Apple M1 running
macOS 15.8.3, two windows presented frames, five wake requests led to
three frames, and the clipboard test read its Unicode text back. See the
[run and remaining failures](progress/2026-12-29-arm.md#second-native-runs).
To repeat the window, wake and clipboard checks on a Mac, run

```bash
cargo test -p div-platform --features macos,menu,dialog \
  --test multi_window --test wake --test clipboard
```

## What an app gets

| Part | On macOS |
|---|---|
| Window and event loop | winit, the same code as on Windows and Linux |
| Frames | Software frames, shown by a Core Animation layer in the sRGB color space. `BackendPreference::OpenGl` is an error; `Auto` and `Software` are the same |
| Clipboard | Plain text, HTML (`public.html`) and an app's own formats on the general pasteboard |
| Cursor | Every CSS cursor winit has for macOS |
| Input methods | winit's: marked text becomes a composition, its end a commit. They are off in a password field |
| File dialogs (`dialog`) | The system's open and save panels, as a sheet of the window they belong to |
| Menus (`menu`) | The menu bar at the top of the screen shows the menus of the window that has the focus |
| Dark mode, Reduce motion, Increase contrast, Reduce transparency | Read at the start and followed while the app runs |
| Links, "show in folder" | The user's browser and the Finder, through `/usr/bin/open` |
| Icon | A program without a bundle, such as one `cargo run` starts, shows its windows' icon in the Dock. In a bundle the icon is the bundle's |
| App folders | `~/Library/Application Support/<id>/data` and `/config`, and `~/Library/Caches/<id>` |

## The app's own menu

macOS puts a menu with the app's name first. Div fills it in every app, also
without the `menu` feature: About, Services, Hide, Hide Others, Show All and
Quit. The name is the bundle's, or the program's when it runs without a
bundle.

Quit (Command-Q) asks every window to close, as its close button does. If one
of them stays open, for example to ask about unsaved text, the app stays too.
Quit in the Dock's menu and logging out do the same.

The menus of a window follow behind it:

- `Modifiers::PRIMARY` is Command here and Control elsewhere.
- macOS chooses the item itself when its keys are pressed, so the page sees no
  key event for them.
- Only shortcuts with Command or Control, and the function keys, are given to
  macOS. It shows no other shortcut in the menu; the app still answers to it.
- The bar can hold only menus. An item placed there directly gets a menu of
  its own, and a separator there is left out.

The last menu is Window, with Minimize (Command-M), Zoom, Toggle Full Screen
(Control-Command-F) and Close Window (Command-W), which asks the app as the
close button does. An app that has a menu named Window keeps its own instead,
and a shortcut that one of the app's items uses is the app's: an item Close Tab
with Command-W takes the place of Close Window.

## Keys in text

A window on macOS has the keys of the Mac in text fields and in elements with
`contenteditable`. They follow the "Document shortcuts" of Apple's guide [Mac
keyboard shortcuts](https://support.apple.com/102650); no recording of Chrome on
macOS confirms them yet.

| Keys | What they do |
|---|---|
| Command with A, C, X, V, Z, Shift-Z | Select all, copy, cut, paste, undo, redo |
| Option with Left, Right | Move by a word |
| Option with Up, Down | Move to the start or end of the paragraph, then to the next one's |
| Command with Left, Right | Move to the edge of the line |
| Command with Up, Down | Move to the start or end of the text |
| the same with Shift | Select |
| Option with Delete or Forward Delete | Delete a word |
| Command with Delete, Control-K | Delete to the start or the end of the line |
| Control with A, E, F, B, P, N, H, D | Start and end of the line, one character on or back, one line up or down, delete back or forward |
| Home, End, Page Up, Page Down | Scroll; the caret stays |

Control with C, X, V or Z does nothing there. Option with a letter types the
character that the keyboard layout gives. In a test without a window an app has
the same keys on every system, and Command works as Control does.

A press of the left button with Control held is one of the right button: it
opens the context menu and clicks nothing. In a `<select multiple>` a click
with Command adds an option to the choice or takes it back, and Command-A
chooses them all.

## File dialogs

A panel shows no list of filters. It lets the user choose files with an
extension of any filter, or every file if one filter names none. Of an
extension with a dot in it, such as `tar.gz`, the panel knows the last part.
The title is shown as the message at the top of the panel.

`div_platform::dialog::show` waits for the user and belongs on a thread other
than the main one, while the event loop runs. On the main thread it opens the
panel with a loop of its own.

## What is missing

- Notifications (`notification`) and tray icons (`tray`). An app that uses them
  compiles. The permission for notifications is `Denied` and one that is made
  all the same gets an `error` event; `TrayHandle::is_available` stays `false`.
- Popups, such as a select's list, stay inside their window. A borderless
  window would take the keyboard from its owner.
- The Dock's icon is drawn from a picture of 128 pixels, so it is not sharp
  where it is shown larger.
- Command with Up and Down scrolls nothing while no text has the caret.
- Text that the system inserts without composing it first does not arrive, such
  as a character from the emoji picker (Control-Command-Space): winit passes on
  composed text and keys only.
- Control with O and T does nothing. Access keys (`accesskey`) do not work.
- `mousedown` for a click with Control has `button` 2. Which one Chrome has on
  macOS is not recorded.
- Pinching and the other gestures of a trackpad do nothing. Scrolling works.
- An app that stays open does not tell macOS so: a logout waits for it until
  macOS gives up.
- Files that the user opens with the app in the Finder do not reach it.
- The accent color and the blinking speed of the caret are not read.
- A mouse wheel without precise scrolling moves 100/3 pixels per line, the size
  of a line on Windows. Chrome's own value on macOS is not measured.
