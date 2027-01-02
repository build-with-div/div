# Changelog

## 0.1.0-alpha.1

The first alpha is in preparation. After publication, install the `div`
command from crates.io with `cargo install --locked --version =0.1.0-alpha.1 div-cli`.
Cargo builds the CLI locally. New apps use `divui` (imported as `div`),
with optional `div-components`. On the first app build the CLI can download
a compatible Skia library from Div’s GitHub Releases, verify its SHA-256
digest and reuse it. The [installation guide](site/src/content/docs/docs/getting-started.md)
also covers building Skia from source.

The [comparison with Chrome](docs/progress/2027-01-01-chrome-comparison.md)
covers the main CSS suite, Grid and HTML dialogs. The [platform checks and
limits](docs/status.md) describe the evidence behind this preview.

This section covers everything since the
import into this repository on 11 November 2026, and "before" means the state at
that import. Each change has a record in [`docs/progress`](docs/progress).

### Breaking changes

**Behavior**

- `For`, `Show`, `DynChild`, `ErrorBoundary`, `PresenceFor` and `PresenceShow`
  put their content straight into the parent. There is no `span` or
  `display: contents` box around it any more, so `ul > li`, `:first-child` and
  `li + li` match as on the web. Remove selectors and tree walks that expect
  the wrapper.
- A document has a real `html` element with a `body` in it, and
  `Document::body()` returns that `body`. Before, it was the viewport. Use
  `Document::document_element()` to scroll the page, and `Document::on` for
  events of the document itself (RFC 0022).
- A mouse sends `pointer*` events as well as `mouse*` events. Code that
  listens to both handles a press twice (RFC 0007).
- Wheel events have the web's direction and distance, with
  `Event::delta_mode`.
- Event listeners, effects and cleanups run with their document and context
  current. An effect that keeps triggering itself is stopped after 100 runs
  and reported to `Document::on_error`.
- Signals, memos and everything else created in a scope are freed with it.
  Create state that outlives a component, for example state that two windows
  share, outside that component.
- A native app contains a panic in a callback and reports it, and an
  `ErrorBoundary` can replace the failed part. Headless documents pass the
  panic on, unless `Document::set_panic_policy` says otherwise.
- `focus`, `blur`, `focusin` and `focusout` fire only while the window has the
  system's focus, as in Chrome. `Element::focus` and `divui_element_focus` in
  a window that is not active, or not open yet, still move the focus. The
  element gets its `focus` event when the window becomes active. C and Rust
  code that counts on the event inside the call has to wait for it, or read
  the focused element. Headless documents and `TestApp` have the focus from
  the start. So has a document that Rust code fills before
  `App::run_document`, directly or with `App::mount`: an element focused
  there gets its event at once, and no second one from the window. A listener
  for the window's own `focus` hears it twice when a new window starts and
  nothing in it has had the focus yet, as in Chrome. Set a state there; don't
  count.
- The Tab key scrolls to the element that it focuses, as far as Chrome does.
- `Element::focus()` and `divui_element_focus` scroll the focused element
  into view. In Rust, use `focus_with` with `prevent_scroll` to keep the
  scroll position.
- A click on a label focuses and clicks its control, and Enter in a field
  submits its form. An app that did this itself now does it twice.
- Linux windows are X11 windows only. A Wayland desktop runs them through
  XWayland, which must be installed. Without an X11 display, or without
  `libxkbcommon-x11`, an app stops with an error that names what is missing.
- An app follows its user's contrast theme: the theme's colors replace your
  own, except where you set `forced-color-adjust: none`.
- `<input type="hidden">` has no box with any style preset. Without the
  browser look it was drawn as a text field.
- A `<video>` without a source is 300 by 150 pixels, no longer 0 high. Its
  `width` and `height` count.
- Of the `<details>` elements with the same `name`, one is open at a time.
- In columns on the screen, only `break-before: column` and
  `break-after: column` end a column. `page`, `left`, `right` and `always`
  count when the document is printed.

**Rust API**

- `view!` refuses what compiled before and did nothing useful: `className`,
  `htmlFor`, `onclick` and the like, an attribute given twice, an SVG element
  inside an HTML element, a tag that looks like a misspelt HTML element, and
  the elements `Element::create` refuses. An element of your own whose name is
  close to an HTML one, such as `<group>` to `<hgroup>`, needs
  `Element::create`.
- `Element::on` and `Element::on_capture` return a `ListenerHandle` instead of
  `()`. Dropping the handle does not remove the listener;
  `ListenerHandle::remove` does. A function that ends in `element.on(…)` and
  returns `Result<(), Error>` needs `?; Ok(())`.
- `Element::set_pointer_capture` and `release_pointer_capture` take a
  `PointerId` instead of a `u64`. `PointerId::MOUSE` is the mouse.
- `MouseButton` has the web's names: `Main`, `Auxiliary`, `Secondary`, `Back`,
  `Forward` and `Eraser`. `Left`, `Middle` and `Right` are deprecated aliases.
  An exhaustive `match` needs the new variants.
- `Error` has the new variants `InvalidImage`, `InvalidState`, `InvalidStyle`,
  `NotAllowed` and `StyleSheet`, and `ViewNode` has `Region` and `TextNode`.
  Neither is `#[non_exhaustive]`, so an exhaustive `match` needs new arms.
- `WindowOptions` has the new field `icon`. Code that builds it with a struct
  literal must set it.
- `Document::from_shared_engine` returns a `Result`.
- `div-layout` now stores uncommon `Fragment` fields separately. Replace
  struct literals with `Fragment::new_box` or `Fragment::new_text`, then
  assign overrides. Read moved fields through the fragment instead of
  destructuring them. The [migration example](docs/progress/2026-12-31-retained-geometry.md#migrating-low-level-rust-code)
  also covers moving values out and borrowing children.
- `Frame::pixels` and `SoftwareFrame::pixels` are a `PixelBuffer` instead of a
  `Vec<u8>`. It reads like a slice.
- `PositionArea` holds any `position-area`. It is no longer an enum of nine
  places; `PositionArea::TopLeft` and the others keep their names.
- Code that nothing in Div called is gone. `div-layout`: the module `ruby` with
  `compute_ruby_layout`, `RubyLayout`, `RubyInfo`, `max_ruby_overhang` and
  `clamp_overhang`; the module `inline::first_line` with `FirstLineOverrides`,
  `FirstLineProperty`, `apply_first_line_overrides`, `build_first_line_style`,
  `effective_first_line_style` and `resolve_first_line_style`; in
  `inline::first_letter`, `FirstLetterStyle`, `FirstLetterMetrics`,
  `has_first_letter_content`, `split_first_letter` and the field
  `FirstLetterExtraction::has_letter`. `div-text`:
  `ResolvedEmphasisMark`, `resolve_emphasis_mark`,
  `default_mark_for_writing_mode` and `default_position_for_writing_mode`.
  `<ruby>`, `::first-line`, `::first-letter` and `text-emphasis` work as before.
- `div-components`: `Button`, `Badge`, `Label` and `CardTitle` have new
  parameters, all optional in `view!`. `disabled` and `invalid` take a `bool`, a
  signal or a closure (`BoolProp`). Code that calls the functions without
  `view!` must pass the new arguments. `ButtonSize` has four icon sizes.
- Import unstyled dialog tags and their props from
  `div_components::primitives::dialog::*`. The shorter
  `div_components::primitives::*` still provides `DialogState` and
  `DialogOptions` and can now be used alongside `div_components::*`
  for styled dialogs.
- `Input`, `Textarea` and `CommandInput` take a live `value`. A
  `Signal<String>` also receives edits. Placeholders and text defaults
  accept strings, signals, memos and closures. When constructing props
  structs directly, use `Option<TextProp>` for these fields, for example
  `placeholder: Some("Name".into())`, and set unused fields to `None`.
  This includes choice placeholders and menu radio group defaults.
- `button_type`, `input_type`, the `value` of `RadioGroupItem`, `TabsTrigger`
  and `TabsContent`, the `title`, `description` and `heading` of command parts,
  `invalid_message`, the `width` of `Combobox` and the `gap` of `Form` are
  `String`s. In `view!` they take a plain literal, such as
  `input_type="email"`. Code that builds props structs passes a `String`.
- C ABI: `divui_document_root` gives the `body` element. The page's overflow,
  scroll position and scroll sizes belong to `html`, which the new
  `divui_document_element` gives.
- `div-platform`, which apps do not use directly: `PlatformApplication` lost
  its clipboard methods and gained others, and `CursorIcon`, `PlatformEvent`,
  `WindowCommand`, `KeyboardInput`, `SoftwareFrame` and `WindowOptions` have
  new variants or fields.
- `clipboard::write_text` returns a `Result`. It fails while another program
  keeps the clipboard in use, and cutting then keeps the text.

**New projects**

- `div new` turns on a browser look (`StylePreset::BROWSER`, or
  `div_components::PRESET` in the `shadcn` template). The library's own
  default is still no preset, so existing apps look as before.
- A new project names the commit of Div that its CLI was built from, not the
  branch `main`.
- `div new` writes an app id with `-` where it wrote `_`, because installers
  need that. Projects you have already are not changed.

### Added

- `div_components::prelude::*` brings in styled components, their props
  and state types alongside `div::prelude::*`.
- `div::prelude::*` includes `StylePreset`.
- **Long lists:** `VirtualFor` gives elements only to the rows in sight, so a
  list of 100,000 rows starts and scrolls like a short one. Rows can have any
  height, and what is in sight stays in place when rows above it change. A list
  can start and stay at its end, as in a chat, and scroll to a row. The Tab key
  reaches every row, and screen readers hear which of how many a row is. The
  log viewer is such a list of 100,000 lines
  ([guide](site/src/content/docs/docs/guides/long-lists.mdx),
  [record](docs/progress/2026-12-30-long-lists.md)).
- **Styles:** `stylesheet!`, `style!` and `css!`, which refuse at build time
  what a browser would drop without a word, such as a stray `;` between rules;
  sheets read at run time with `StyleSheet::from_css`, which reports what it
  dropped; the cascade with layers, `@scope`, custom properties and
  `@property`; `@media`, `@supports` and `@container`; pseudo-classes and
  pseudo-elements; shorthands, logical properties, `calc()`, the color
  functions and the container lengths `cqw`, `cqh`, `cqi`, `cqb`, `cqmin` and
  `cqmax`; `@counter-style` and text in `::marker`; `@font-face`.
- **Motion:** transitions, `@keyframes` and their events; `@starting-style`,
  `overlay`, scroll timelines with `scroll()` and `view()`, and animated
  filters, shapes and grid tracks.
- **Layout:** anchor positioning with `anchor()`, `position-area` and
  `position-try`.
- **Printing:** `Document::print` lays a document out in pages and gives a PDF
  file or pictures, with `@page`, margin boxes, page counters and repeated
  table headers. Paper has the page's own colors in a contrast theme and light
  ones in dark mode. There is no print dialog.
- **Elements:** labels, form submission, validation and reset; `<dialog>` with
  `show_modal`, `show`, `close` and `request_close`; popovers; the `toggle`
  event of `<details>`; `<select>`, date, time, color, number, range and file
  fields with their pickers; `<output>`; images with `load`, `error`,
  alternative text, `srcset`, `sizes`, `<picture>` and `loading="lazy"`; list
  markers; a `<video>` that shows the frames your app decodes (`div::video`).
  Div has no player and no decoder.
- **Tree and searches:** `Node` for walking text and elements,
  `query_selector`, `query_selector_all`, `matches` and `closest`.
- **Graphics:** inline SVG with text, gradients, masks, clips and markers; SVG
  files as images; `<canvas>` with a 2D context, `OffscreenCanvas`,
  `ImageBitmap`, and PNG and JPEG export.
- **Input:** Pointer Events, click counting, keyboard scrolling, text
  selection, drag and drop, access keys, context menus, `Event::key`, `code`
  and `location`; `copy`, `cut` and `paste` on every element, and formatted
  text pasted into a `contenteditable` one; data of your own on an event with
  `Event::with_detail`.
- Text inputs, text areas and editable elements have a customizable editing menu on right-click, Menu or Shift+F10.
- **Scroll bars:** the mouse drags the thumb and presses the track and the arrows,
  which go on while they are held
  ([record](docs/progress/2026-12-29-scroll-bars.md)).
- Dragging an empty element leaves nearby scroll boxes still. Scroll thumbs keep the arrow cursor during a drag, and the middle button can operate scroll bars on Linux ([record](docs/progress/2026-12-29-pointer-gaps.md)).
- **Frames and observers:** `request_animation_frame`, `ResizeObserver`,
  `IntersectionObserver`, `match_media`, `resize`, `scrollend` and
  `visibilitychange`.
- **Windows and system:** icons, size limits, maximize, minimize, fullscreen
  and decorations; opening URLs and app folders; formatted text on the
  clipboard; notifications (feature `notification`), a tray icon (`tray`) and
  WebSockets (`websocket`).
- **Accessibility:** roles, names and states from HTML and ARIA, through
  AT-SPI on Linux and UI Automation on Windows; page text that a screen reader
  can read by line, word and character; `Document::aria_notify`; contrast
  themes.
- **macOS** on Apple silicon ([Div on macOS](docs/macos.md)). Windows, menus in
  the menu bar, file panels, notifications, an icon in the menu bar, popups that
  leave their window, the keys of the Mac, text from the emoji picker and
  pinching on a trackpad. Frames are drawn by the processor or with Metal. The
  user's accent and highlight colors, kind of scrollbars and blinking caret are
  followed. Text, controls, scrollbars, keys, selections and system colors are
  compared with Chrome on a Mac. `div build` makes an `.app` that opens from the
  Finder on macOS 11 and later; signing a release is up to you.
- On macOS `App::on_open` gets the files and links that the user opens with the
  app. `files` and `link-schemes` under `[package.metadata.div]` name them.
- Events of Mac keys have the input types `deleteSoftLineBackward`,
  `deleteHardLineForward`, `insertTranspose` and `insertFromYank`.
- `div build --features <list>` turns on features of the app.
- A WebSocket checks the close timeout before writing more data, so a late
  write cannot restart an expired timer.
- **Components:** more than forty shadcn/ui components, from accordion to
  tooltip. A `dark` class or a changed custom property restyles them in place.
  [Component defaults](docs/progress/2026-12-29-everyday.md) let a control
  keep its own state. A text input needs only `<Input />`. Cards and table
  cells can omit `css`, and rows start unselected.
- **CLI:** `div dev` shows a changed CSS file in the running app, without a
  build or a restart; the `shadcn` template; `div build` writes the third-party notices
  and, for Windows installers, an `.ico` file, and `--folder` chooses where the
  app goes; `div doctor` checks more of the machine. New projects can install a
  [finished Skia](docs/skia-archives.md) instead of compiling it: `div`
  downloads the one that fits, checks its SHA-256, and compiles Skia where none
  is published or fits, saying why. `div skia` does this for plain `cargo`. On
  Windows `div new` and `div doctor` check that a project's folder is not too
  deep to compile Skia in.
- **Tests:** queries by role and label, display scales, prepared answers for
  file dialogs, window size and visibility, key presses and drags;
  `div::testing::retained_sizes` and `live_documents` find what an app keeps by
  mistake.
- **Examples and guides:** `components-gallery`, `chart-dashboard`, `markdown`,
  `canvas-board`, `canvas-game`, `motion`, `editor`, `notes`, `settings`,
  `log-viewer`, `tray`, `live-chat`, `video-frames` and others; guides for one
  task each, from lists to "Ship your app".
- **C ABI:** `divui_document_element`, two `display` constants and 163
  constants for style properties. No export was removed, and existing numbers
  are unchanged.

### Changed

- Div needs Rust 1.87 or newer. It was 1.85.
- Of a text that is selected in part, only what lies in the highlight takes the
  selection's color. Letters that stand out of it, such as an italic f, keep
  theirs, as in Chrome.
- A date field that fills in the current year takes it from the computer's time
  zone, not from UTC.
- A `font-size` from a `calc()` that is not a percentage alone is an absolute
  size, as in Chrome, so `monospace` does not make it smaller.
- The focus ring of a list box lies over its options and its scrollbar, as in
  Chrome.
- Page Up and Page Down with the caret on the first or last line of a text area
  go to the start or end of its text, as in Chrome.
- At scales above 1 the grip of a resizable box has Chrome's pixels, and the thumb
  of a horizontal scrollbar stands where Chrome has it in a box that runs from
  right to left.
- On Linux, Div talks to the system's message bus with `zbus` 5.19 and
  `zvariant` 5.15, which repair RUSTSEC-2026-0724, RUSTSEC-2026-0741 and
  RUSTSEC-2026-0752. A message from another program can no longer take up a
  gigabyte of memory.
  If `div new` made your project before, remove the lines for `zbus` and
  `zbus_xml` from its `[patch.crates-io]` table.
- A scroll box counts the margins at the end of its content and all tracks of
  a grid, and ignores boxes without an area, as Chrome does
  ([record](docs/progress/2026-12-30-scroll-child-margins.md)).
- In debug builds, `div-components` warns when a controlled property
  has a signal without its change callback. For example, `Switch` names
  `on_checked_change` when you supply only `checked`.
- Windows and Linux windows show the first frame with a software copy and
  prepare Vulkan in the background when processor drawing is expensive.
  Small updates stay on the processor, which also takes over if the device fails.
- Windows apps without a console show one message box per run for the
  first startup error or unhandled panic. A callback failure leaves
  the window responsive. Later reports go to standard error. Apps
  started in a terminal keep printing there.
- The eleven Windows demos have the Div icon. File properties show the
  demo name, its version and “Div contributors” as the company.
- [ARM64](docs/progress/2026-12-29-arm.md) on Windows and Linux, with
  [demo programs and a finished Skia](docs/progress/2026-12-30-arm64-packaging.md).
- The Linux demo packer strips symbols from copies of the programs.
  The build folder keeps the original binaries.
- `DIV_RENDER_PNG` lets finite startup animations finish, up to three
  seconds of document time. Loops stay on their first frame.
- The components gallery opens on a design review. Change team replies,
  edit meeting details or pick a date and time. Try the checklist, reminders
  and notes with a live word count in light and dark side by side.
- After a click, pressing Ctrl, Alt or Meta keeps the focus ring hidden
  on buttons, links, checkboxes and focusable divs. Shift still shows it.
- A select that displays several rows, such as `<select size="4">`,
  no longer shows a drop-down arrow.
- Shaping text in a static font no longer copies the whole font file to read a face index. This speeds up first layout, especially for large fallback fonts.
- The browser style preset now builds its rules directly into one sheet, saving about 331 KB per process on Windows.
- Frames can skip building pointer targets and client rectangles until something asks for them.
- Repeated scrolling can skip searching the page for sticky boxes and fixed backgrounds.
- Recording ordinary flex and grid items can skip repeated searches for stacking order.
- Grids can skip measuring items to size rows or columns made entirely of fixed lengths.
- Laying out large grids uses less temporary storage for item fragments.
- Short flex rows and columns keep less memory for their child boxes.
- Animation frame callbacks that leave a window unchanged can finish without presenting a frame.
- Recording plain text can skip font lookups for decorations and baseline adjustments.
- Large accessibility trees compare nodes in traversal order and sort only references to changes.
- Rows with the same style inputs share cascade results, making long lists faster to build.
- Elements that an app builds before it attaches them get their styles in one
  step, when something first reads them. Table and list elements share styles
  as other elements do. A styled table of 1,000 rows with a button in each is
  ready in under half a second in a release build, where it took almost six.
- Linux X11 apps can use the IBus portal on the session bus. Div connects
  in the background and falls back to XIM if the portal is unavailable.
  A new focus can reconnect after an input service restart. Late commits
  from a previous field are discarded.
  A replayed Ctrl+A from an input method no longer inserts a control byte.
- Focus puts the caret into a `contenteditable` element, before the `focus`
  event. An empty one shows its caret at once, and the first letter typed
  into it reaches the input method. A selection that a program sets in such
  an element focuses it.
- Editable elements report an active composition during start and update.
  Cancelling a preview in a text field sends `beforeinput` while the
  preview is still present. Windows and X11 coalesce a synthetic empty
  preview with the commit that follows it.
- Failed validation checks now mark native fields invalid in the
  accessibility tree. The Windows adapter still omits this state.
- Screen readers get the native window title when the window has no
  explicit accessible name. `SelectTrigger` accepts `aria_label` for
  controls without a visible label.
- Windows apps move Ctrl+Right to the next word or punctuation in text
  controls. Command dialogs now expose their title and description to
  screen readers. A form `Field` can use `invalid_message` to keep the
  same validation hint while the user types.
- Text that an input method composes is underlined in `contenteditable`
  elements too, and the line has Chrome's place, length and thickness in all
  editors. `line-height` moves the text of an input as in Chrome.
- Input methods can position the caret inside composing text. The demos expose
  more labels and control states, and Escape then Tab leaves the Markdown editor.
- Dialogs, alert dialogs and sheets close without a dark flash, and a menu, a
  list or a popover no longer starts its opening again when something on the
  page scrolls. Popups start on a whole device pixel, so that their text stays
  in place as the opening ends.
- `Auto` changes from the processor to Vulkan in the middle of drawing that
  goes on, such as scrolling, and no longer when a popup opens or closes.
- Text in popups and other independent layers uses grayscale smoothing
  when the layer lacks an opaque background. Text on the page can keep
  its color smoothing in the same frame.
- Text and lines are closer to Chrome: text widths, lines beside floats, where
  a line can end at an inline element, inside markers, `text-indent`,
  `vertical-align`, underlines, emphasis marks and balanced text. Lines can
  break in other places than before.
- Above a display scale of 1, pages are laid out in device pixels, as Chrome
  does (RFC 0011). Boxes and text can move by up to a device pixel.
- After a change, Div restyles, lays out and repaints less of the page than
  before, and a pointer move draws a frame only when something looks different.
  What still needs a full pass is in the records of
  [incremental layout](docs/progress/2026-12-25-incremental-layout.md) and
  [frame cost](docs/progress/2026-12-25-frame-cost.md).
- Pictures named by `url()` in CSS, waiting restyles and decoded pictures no
  longer pile up in an app that runs for a long time.
- An element that moves with `move_before` keeps its running transitions and
  animations.
- On Linux an installed font name stands for the family that Fontconfig ranks
  first, and fonts without TrueType or CFF tables, such as Type 1, are not used.

### Known limits

[Status](docs/status.md#known-limits) has the ones that an app's author meets
first. Also:

- A popover does not find its own button without an `anchor-name`, and the
  `style:` attributes of `view!` don't take `anchor()`.
- Notifications have no buttons or pictures, and a click after the app has
  ended does not start it. The tray icon was tested against stand-ins and not
  yet on real desktops.
- 32 of the 643 recorded print cases, 32 of the 428 recorded pastes and 18 of
  the 112 recorded tables with collapsed borders differ from Chrome. So do 17
  of 250 pages that are printed while they are in use, nearly all with a scroll
  timeline. The tests name each.
- A fixed box inside an element with `clip` or `clip-path` is not cut, and
  `::marker` has no animations.
- WebSockets use no SOCKS proxy and don't read the system's proxy settings.

## 0.2.0 — internal, never published

A number from before the first public version. The crates had it until
0.1.0-alpha.1.

- Converged the Rust framework, headless renderer, C ABI, and Linux runtime on
  the retained Div engine, written in Rust.
- Added a generated typed style schema and compile-time checked `view!` style
  literals; removed supported HTML, CSS-text, and generic string-style paths.
- Added immutable scenes, deterministic lifecycle invalidation, hit testing,
  core controls/editing, typed animation timelines, resources, and retained
  accessibility semantics.
- Added X11 and Wayland operation, OpenGL presentation, software fallback,
  Linux clipboard/IME/event normalization, and AccessKit integration for Rust
  applications.
- Replaced the historical C API with a versioned, panic-contained 84-symbol
  typed ABI and matching headless C examples.
- Added 36 application conformance cases, exact 5,731-render replay, fuzzing,
  sanitizers, Miri, performance/memory gates, and reproducible SDK/package
  tooling.

Final release is blocked on the open qualifications in
`docs/v02/release.md`, including C-owned Linux window parity, retained promoted
animation layers, physical-GPU/AT-SPI runs, and signed dual-architecture
artifacts.
