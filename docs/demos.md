# Demos

The programs in `examples/rust` show what an app made with Div looks like and
does. Div draws each window on the processor first. It can switch to
[the graphics card](../site/src/content/docs/docs/rendering.md#window-drawing),
with Vulkan or, on a Mac, Metal. The apps use no web view or JavaScript.

## How to start one

[The release](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1)
has eleven of the demos as programs for Windows and Linux, x64 and ARM64. Download the archive
for your system, unpack all of it and start a program; the README in it says
what else that needs. The programs are not signed, so Windows may warn before
it starts one. Delete the folder to remove them. The notes and settings
programs also keep a folder in your own data folder; the README names it.

For Windows 11 on ARM, choose the archive ending in `windows-aarch64.zip`.
For Linux ARM64, choose the one ending in `linux-aarch64.tar.gz`. The Linux
demos use X11, so a Wayland desktop needs XWayland.

If a graphics overlay appears on Windows, you can
[run a demo on the processor for one launch](../site/src/content/docs/docs/troubleshooting.mdx#a-graphics-overlay-on-windows)
or change the overlay's notifications and keep GPU acceleration.

That release has no archive for Macs. On a Mac with Apple silicon, build the
demos as described next; an app made that way opens from Finder.

To build any demo from source, get a copy of this repository and the
[development tools](DEVELOPMENT.md#prerequisites). From the repository's
folder, run the command for your system.

```
cargo run --locked --release --package components-gallery --features windows
cargo run --locked --release --package components-gallery --features linux
cargo run --locked --release --package components-gallery --features macos
```

For another demo, put its name (in brackets in the headings below) in place of
`components-gallery`.

On a Mac this makes an app for Finder, `out/demos/notes/Notes.app`:

```
cargo run --locked --package div-cli -- build --locked --features macos --manifest-path examples/rust/notes/Cargo.toml --out out/demos --folder notes
```

`--release` matters: a debug build works, but it is several times slower.
The first build takes a while, because it compiles the graphics library.
On Windows such a build opens no console window beside the demo's own.
Without a feature most demos open no window. They write a picture of
themselves to the current folder instead, or say which feature they need.

The eleven programs bring their fonts: Geist, Geist Mono and Inter. Text in a
script that these fonts lack is drawn with your system's.

Four of the demos are pictured below, in use. The pictures show no font but the
bundled ones. The mouse pointer in them was added afterwards.

## The ones to start with

### Components gallery (`components-gallery`)

<picture><source media="(prefers-reduced-motion: reduce)" srcset="../site/src/assets/showcase/demo-components-gallery.png"><img src="../site/src/assets/showcase/demo-components-gallery.webp" width="480" alt="The components gallery in its dark theme: a command palette opens and finds 'Billing' while 'bil' is typed, then a dialog with two text fields opens and closes"></picture>

The gallery opens on a design review in light and dark side by side.
Check off a task to move the progress bar, adjust the reminder slider or
type a note to see the word count. Each panel has its own state. The demo
keeps these changes until you leave Overview and sends no reminders.

Choose a component on the left to try the individual shadcn/ui examples,
including forms, menus, dialogs, a command palette, tables and toasts.
The switch above the list shows one theme or both.

- Known limits: links inside the examples (breadcrumb, pagination, navigation
  menu) lead nowhere. Shortcuts written beside menu items are labels; the
  gallery does not act on them. In the view with both themes a light
  toast appears on the left, over the component list.

### Chart dashboard (`chart-dashboard`)

<picture><source media="(prefers-reduced-motion: reduce)" srcset="../site/src/assets/showcase/demo-chart-dashboard.png"><img src="../site/src/assets/showcase/demo-chart-dashboard.webp" width="720" alt="The chart dashboard in its dark theme, with area, bar, line and ring charts. The mouse moves over a chart and a small box shows the values of each day, the year changes from 2025 to 2026, and the bars of the sales chart go from stacked to grouped"></picture>

A page of figures with area, bar, line and ring charts. Point at a chart to
read its values, choose another year or period, stack or group the bars, and
switch the theme. The page changes from two columns to one with the window's
width.

- Known limits: the figures are made up.

### Markdown (`markdown`)

<picture><source media="(prefers-reduced-motion: reduce)" srcset="../site/src/assets/showcase/demo-markdown.png"><img src="../site/src/assets/showcase/demo-markdown.webp" width="720" alt="The Markdown editor: text typed on the left shows at once on the finished page on the right, a task is ticked, the page scrolls to a table and to coloured code, and the window changes to the dark theme"></picture>

An editor with the finished page beside it. It has a toolbar, tasks that you
can tick in the page, highlighted code, light and dark, and HTML export. Give
a file's path to open it: append `-- README.md` to the command.

Tab indents the text and Shift+Tab removes indentation. To leave the text,
press Escape and then Tab to go forward or Shift+Tab to go back.

- Known limits: scrolling the text moves the page along, but scrolling the page
  leaves the text where it is. The text itself is not coloured.

### Canvas board (`canvas-board`)

A drawing board: rectangles, ellipses, lines, a pen and text, with undo and
redo, zoom with the wheel and moving with the middle button. "Save PNG" writes
the drawing to a file.

- Known limits: always light. Shapes can be moved and deleted, not resized.

### Motion (`motion`)

Small animations that can be interrupted at any time: a keyframe sequence, a
spring that you can drag, list rows that glide to their new places, and a
message that fades out before it goes.

- Known limits: always dark. With reduced motion switched on in the system, things
  change at once, on purpose.

### Sign up (`signup`)

<picture><source media="(prefers-reduced-motion: reduce)" srcset="../site/src/assets/showcase/demo-signup.png"><img src="../site/src/assets/showcase/demo-signup.webp" width="480" alt="The sign-up form: 'Create account' on the empty form marks the fields in red with a message at each, the messages go away as the fields are filled in, and at the end an answer says that the account was created"></picture>

One form with everything a form needs: checks with messages at the fields,
a list, radio buttons, a switch and full use from the keyboard. The address
`taken@example.com` shows an answer from the "server".

- Known limits: always light. Nothing is sent anywhere.

### Notes (`notes`)

Notes with a search field, each one a text file on the disk. It saves by
itself when you stop typing, and asks before it deletes. Ctrl+N makes a note,
Ctrl+F goes to the search field. Right-click in a field for the editing menu.
Pass `-- my-notes` to keep the notes in the `my-notes` folder.

- Known limits: always light. Opening a folder reads every file and builds
  a row for each note.
  Changes that another program makes to the files show up after a restart.

### Settings (`settings`)

A settings window with three tabs: a form that checks what you type, a theme
and an accent color that change at once, and a proxy with a switch. It keeps
the settings in a text file; add a path to choose which.

- Known limits: the settings change nothing outside the window.

### Log viewer (`log-viewer`)

100,000 lines with a filter for words and levels, and a follow mode that keeps
the newest line in sight. It makes a log up, or reads the file whose path you
add: `-- my.log`.

- Known limits: always light. The filter searches a lowercase copy of every
  line, so a large log needs extra memory. Long lines do not wrap, and text
  can be selected only in the rows in sight. It shows at most about 1.6 million
  lines.

The website's guides walk through all three examples.

## More demos

### Editor (`editor`)

A plain text editor with line numbers, find, undo, a system menu and open and
save dialogs. It asks before it throws changes away.

- Known limits: always light, no coloured code and no line wrapping.

### Canvas game (`canvas-game`)

Ember Catch: catch the embers and dodge the cinders with the arrow keys or A
and D. Space starts a round.

- Known limits: no sound, no pause.

### Todo (`todo`)

The usual list in about 150 lines, with plain CSS. It follows the system's
light or dark theme.

- Known limits: the list is gone when the window closes.

### Charts (`charts`)

An earlier, smaller chart page, useful to read as code: the charts are written
as SVG by hand.

- Known limits: always light, and the charts have a fixed width. The chart dashboard
  is the one to look at.

## One feature each

These are short programs to read, with the browser's plain look.

| Demo | What it shows | Known limits |
|---|---|---|
| `multi-window` | Several windows that share one value; a window that can refuse to close | |
| `tasks` | Background work, timers and data that loads, while the window stays alive | |
| `dialogs` | The system's open, save and folder dialogs | |
| `menus` | The app menu with shortcuts, a check mark and the edit commands | |
| `tray` | An icon beside the clock with a menu; the app goes on while its window is closed | On Linux it needs a panel that shows status notifier items |
| `clipboard` | Reading and writing the system clipboard's text | Text only |
| `input-methods` | Compose text in a form field, a text area and an editable element. Use `--log` to print each event and value as JSON. | Use sample text only. See the [manual checks](CI.md#screen-readers-and-input-methods). |
| `fetch` | A web request without blocking the window | Loads `https://example.com/`; set `DIV_FETCH_URL` for another address |
| `live-chat` | A chat over a WebSocket, with its own small server | The room is inside the app; set `DIV_CHAT_URL` to the address that another copy prints to join that one |

## The demos as programs

The [Demo package workflow](CI.md#demo-package) builds all eleven programs
on x64 and ARM64 Windows and Linux. Each archive includes a README and
the licence texts. A workflow run creates artifacts, and a release has
its own list of downloads.

## Your own app

`div new my-app` makes a new project. `--template minimal` is one window and
one button in a single file, `default` adds a menu, state and tests, and
`shadcn` starts with the components of the gallery.
