# Windows on macOS

Div opens windows on macOS with the feature `macos`. `desktop` turns on the
runtimes of every system, and each counts only on its own, so an app that
names `desktop` needs no change. Nothing of Div is on crates.io; `div new` writes
the dependency, with the version of your `div` command:

```toml
[dependencies]
divui = { git = "https://github.com/build-with-div/div", tag = "v0.1.0-alpha.1", features = ["desktop", "menu", "dialog"] }
```

The window tests run on a Mac with a screen. Small windows appear for some
seconds, and some of them take the focus:

```bash
cargo test -p div-platform --features macos,menu,dialog \
  --test multi_window --test wake --test clipboard --test mac_window_state
cargo test -p divui --features macos,menu,dialog,tray,notification,testing \
  --test popup_windows --test mac_window_pixels --test mac_system_input \
  --test mac_tray --test mac_notification --test mac_open_requests
```

## What an app gets

| Part | On macOS |
|---|---|
| Window and event loop | winit, the same code as on Windows and Linux |
| Frames | Drawn by the processor or with Metal, in the sRGB color space ([below](#drawing)) |
| Popups | A select's list, a menu or a tooltip can leave its window. It takes no focus and no keyboard from it |
| Notifications (`notification`) | Notification Center, for an app that `div build` made. macOS asks the user the first time. A program without a bundle, such as one `cargo run` starts, has none: the permission is `Denied` and a notification gets an `error` event |
| Tray icon (`tray`) | An icon in the menu bar, 18 points high, with a tooltip and a menu. The app hears left, middle and double clicks; a right click or one with Control opens the menu |
| Clipboard | Plain text, HTML (`public.html`) and an app's own formats on the general pasteboard |
| Cursor | Every CSS cursor winit has for macOS |
| Input methods | winit's: marked text becomes a composition, its end a commit. They are off in a password field |
| Other inserted text | A character from the emoji picker (Control-Command-Space) and dictated text go into the focused field |
| Trackpad | Scrolling, and pinching as in Chrome: a `wheel` event with `ctrl_key`. Chrome gives a page no other gesture, and neither does Div |
| Mouse wheel | 40 pixels for each line that macOS reports, which speeds up when the wheel turns fast |
| Files and links | What the user opens with the app in the Finder, on the Dock's icon or by a link reaches it ([below](#files-and-links)) |
| Maximize, minimize, fullscreen | The system's zoom, Dock and fullscreen space. What an app changes while macOS animates fullscreen is done after it |
| File dialogs (`dialog`) | The system's open and save panels, as a sheet of the window they belong to |
| Menus (`menu`) | The menu bar at the top of the screen shows the menus of the window that has the focus |
| Dark mode, Reduce motion, Increase contrast, Reduce transparency | Read at the start and followed while the app runs |
| Accent and highlight color, scrollbars, caret | The user's choices, followed while the app runs ([below](#the-users-settings)) |
| Links, "show in folder" | The user's browser and the Finder, through `/usr/bin/open` |
| Icon | A program without a bundle, such as one `cargo run` starts, shows its windows' icon in the Dock, from the picture for a Retina display. In a bundle the icon is the bundle's |
| App folders | `~/Library/Application Support/<id>/data` and `/config`, and `~/Library/Caches/<id>` |

## Drawing

An app starts with the processor, which shows its first frame soonest. It moves
to the graphics card, through Metal, when its frames keep the processor busy.
`BackendPreference::Metal` or `Software` in the app's options chooses one, and
`DIV_RENDERER=metal` or `DIV_RENDERER=processor` in the environment does so for
one run. `BackendPreference::OpenGl` is an error on macOS.

Both draw at the display's rate, 120 frames a second on a display that has it. A
frame of the processor is shown in tiles, and only those that changed are made
again. The [record](progress/2026-12-31-macos-support.md#speed) has the
measurements.

## The user's settings

Each is Chrome's way of following System Settings, as recorded on a Mac:

- **Accent color.** Checkboxes, radio buttons, sliders and progress bars have it,
  unless it is blue: then they keep Chrome's own blue. `accent-color` in a style
  sheet goes before it. Focus rings stay blue.
- **Highlight color.** Selected text lies on it. The CSS color `Highlight` does not
  change.
- **Scrollbars.** "When scrolling", or "automatically" with a trackpad, gives bars
  that lie over the page, show while it scrolls and then fade. "Always" gives
  bars that take up room. A click in the track jumps to the next page or to the
  spot, as the user has chosen, and Option with the click does the other.
- **Caret.** It blinks at the speed that the two user defaults
  `NSTextInsertionPointBlinkPeriodOn` and `...Off` set, and stays still with
  "Prefer non-blinking cursor" of macOS 15 and later.

## Files and links

Name what the app opens in `Cargo.toml`. `div build` writes it into the app, and
macOS then offers the app for these files and links:

```toml
[package.metadata.div]
files = [{ name = "Note", extensions = ["note", "md"] }]
link-schemes = ["notes"]
```

The running app gets them in `on_open`. One that is not running is started first,
and `on_open` gets them as soon as it runs:

```rust
App::new("dev.example.notes")
    .on_open(move |opened| {
        for item in opened {
            match item {
                Opened::File(path) => { /* a file or a folder */ }
                Opened::Link(link) => { /* such as notes:today */ }
                _ => {}
            }
        }
    })
```

Windows and Linux start the program again with the path or the link as an
argument, and never call `on_open`. Add `role = "viewer"` to files that the app
only shows. The [editor](../examples/rust/editor) demo opens text files this
way.

## The app's own menu

macOS puts a menu with the app's name first. Div fills it in every app, also
without the `menu` feature: About, Services, Hide, Hide Others, Show All and
Quit. The name is the bundle's, or the program's when it runs without a
bundle.

Quit (Command-Q) asks every window to close, as its close button does. If one
of them stays open, for example to ask about unsaved text, the app stays too.
Quit in the Dock's menu and logging out do the same. An app that stays says so
to macOS, and can be asked again.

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
`contenteditable`: those of the system's own list, each with the effect that it
has in Chrome 147, recorded on a Mac (`mac-keys-v1`).

| Keys | What they do |
|---|---|
| Command with A, C, X, V, Z, Shift-Z | Select all, copy, cut, paste, undo, redo |
| Option with Left, Right | Move by a word |
| Option with Up, Down | Move to the start or end of the paragraph, then to the next one's |
| Command with Left, Right | Move to the edge of the line |
| Command with Up, Down | Move to the start or end of the text. Without a caret the page scrolls to its start or end |
| the same with Shift | Select |
| Option with Delete or Forward Delete, Control-Option-Delete | Delete a word |
| Command with Delete | Delete to the start of the line |
| Control-K | Delete to the end of the paragraph, or the line break at its end |
| Control-Y | Insert what the keys of the last three rows deleted |
| Control with Left, Right | Move to the edge of the line |
| Control with A, E | Start and end of the paragraph |
| Control with F, B, P, N, H, D | One character on or back, one line up or down, delete back or forward |
| Control-Option with F, B | Move by a word |
| Control-O, Control-T | Insert a line break after the caret; exchange the two characters around it |
| Home, End, Page Up, Page Down | Scroll; the caret stays. With Shift they select |
| Option with Page Up, Page Down | Move the caret by a page |

The access key of an element (`accesskey`) is its letter with Control and
Option, as in Chrome on a Mac.

Control with C, X, V or Z does nothing there. Option with a letter types the
character that the keyboard layout gives. In a test without a window an app has
the same keys on every system, and Command works as Control does.

A key that moves the caret out of a selection, or extends one, starts at the end
that macOS takes, which is not always the one that the other systems take.
Delete takes the last accent of a letter that has some, and the whole of an
emoji.

A press of the left button with Control held opens the context menu and clicks
nothing. As in Chrome the page sees `mousedown` and `mouseup` with `button` 0 and
`ctrl_key`, and `contextmenu`. In a `<select multiple>` a click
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

Nothing known. Two things work in the code and need a person to confirm them: a
notification that appears after the user has allowed it, and a pinch with real
fingers.
