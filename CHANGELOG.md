# Changelog

## Next version, after alpha.1

Not published. Each change has a record in [`docs/progress`](docs/progress),
dated 26 or 27 December 2026.

### Breaking changes

**Behavior**

- `stylesheet!` and `StyleSheet::parse` refuse a stray `;` between or after
  rules, and a string that is not closed on its line. A browser drops the rule
  after such a mistake. Delete the `;`. `StyleSheet::from_css` reads the sheet
  as a browser does and reports what it dropped.
- Setting `open` on a `<details>` from code, for example with `set_open`,
  fires `toggle`, as in Chrome. Of the elements with the same `name`, one is
  open at a time.
- `<input type="hidden">` has no box with any style preset. Without the
  browser look it was drawn as a text field before.
- `outer_html` shows the attributes that were written, not what is in a field
  now. A typed password is no longer in it.
- `copy`, `cut` and `paste` fire for every element, not only for fields, and
  a paste into a `contenteditable` element brings its formatting.
- The plain text of a selection has one line break between a heading or a
  list and a paragraph, where it had two.
- A listener for the window's `focus` hears it twice when a new window starts
  and nothing in it has had the focus yet, as in Chrome. Set a state there;
  don't count.
- A `<video>` without a source is 300 by 150 pixels, no longer 0 high. Its
  `width` and `height` count.
- In columns on the screen, only `break-before: column` and
  `break-after: column` end a column. `page`, `left`, `right` and `always`
  count when the document is printed.
- An app follows its user's contrast theme: the theme's colors replace your
  own, except where you set `forced-color-adjust: none`.
- `text-transform: full-width` and `full-size-kana` are refused in style
  sheets, as in Chrome.
- `div new` writes an app id with `-` where it wrote `_`, because installers
  need that. Projects you have already are not changed.

**Rust API**

- `Frame::pixels` and `SoftwareFrame::pixels` are a `PixelBuffer` instead of a
  `Vec<u8>`. It reads like a slice.
- The computed `animation-duration` is an `AnimationList<AnimationDuration>`,
  because the property can be `auto`.
- `PositionArea` holds any `position-area`. It is no longer an enum of nine
  places; `PositionArea::TopLeft` and the others keep their names.

### Added

- **Styles:** `animation-timeline` with `scroll()` and `view()`,
  `@starting-style`, `overlay`, `clip`, animated filters, shapes and grid
  tracks; `@scope`; `:user-valid`, `:user-invalid`, `:in-range`,
  `:out-of-range`, `:default` and `:dir()`; more media features;
  `@counter-style`, text in `::marker`, `text-underline-position`; web fonts
  named by `url()` in sheets that are read at run time.
- **Layout:** anchor positioning with `anchor()`, `position-area` and
  `position-try`, and the lengths `cqw`, `cqh`, `cqi`, `cqb`, `cqmin` and
  `cqmax`.
- **Printing:** `Document::print` lays a document out in pages and gives a PDF
  file or pictures, with `@page`, margin boxes, page counters and repeated
  table headers. Paper has the page's own colors in a contrast theme and light
  ones in dark mode. There is no print dialog.
- **Elements:** groups of `<details>`, `srcset`, `sizes` and `<picture>`,
  `loading="lazy"`, `<output>`, and a `<video>` that shows the frames your app
  decodes (`div::video`). Div has no player and no decoder.
- **Events and searches:** `IntersectionObserver`, `scrollend`,
  `query_selector`, `query_selector_all`, `matches`, `closest`, and data of
  your own on an event with `Event::with_detail`.
- **Desktop:** notifications (feature `notification`), a tray icon (`tray`),
  WebSockets (`websocket`), and formatted text on the clipboard.
- **Accessibility:** contrast themes, `Document::aria_notify`, and page text
  that a screen reader can read by line, word and character.
- **macOS:** the window code, menus and dialogs are written and pass a type
  check for Apple silicon. Nobody has run Div on a Mac yet.
- **Tools and guides:** `div build --folder`, an `.ico` file for Windows
  installers, and the guides "Ship your app", "Motion", "Accessibility",
  "Video", "WebSocket", "Notifications" and "Tray icon"; the examples `notes`,
  `settings`, `log-viewer`, `tray`, `live-chat` and `video-frames`.
- **For tests:** `div::testing::retained_sizes` and `live_documents` find what
  an app keeps by mistake.

### Changed

- Text and lines are closer to Chrome: text widths, lines beside floats, where
  a line can end at an inline element, inside markers, `text-indent`,
  `vertical-align`, underlines, emphasis marks and balanced text. Lines can
  break in other places than before.
- An app draws and copies less when it starts and while nothing changes, and a
  pointer move draws a frame only when something looks different.
- Pictures named by `url()` in CSS, waiting restyles and decoded pictures no
  longer pile up in an app that runs for a long time.
- An element that moves with `move_before` keeps its running transitions and
  animations.

### Known limits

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

## 0.1.0-alpha.1

The first public version: a [GitHub release](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1)
with eight demo programs for Windows and Linux, and the `div` command to install
from its tag. Nothing is on crates.io. This section covers everything since the
import into this repository on 11 November 2026. Each change has a record in
[`docs/progress`](docs/progress).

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
  there gets its event at once, and no second one from the window.
- A click on a label focuses and clicks its control, and Enter in a field
  submits its form. An app that did this itself now does it twice.
- Linux windows are X11 windows only. A Wayland desktop runs them through
  XWayland, which must be installed. Without an X11 display, or without
  `libxkbcommon-x11`, an app stops with an error that names what is missing.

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

### Added

- **Styles:** `stylesheet!`, `style!` and `css!`; sheets read at run time with
  `StyleSheet::from_css`; the cascade with layers, custom properties and
  `@property`; `@media`, `@supports` and `@container`; pseudo-classes and
  pseudo-elements; shorthands, logical properties, `calc()` and the color
  functions; transitions, `@keyframes` and their events; `@font-face`.
- **Elements:** labels, form submission, validation and reset; `<dialog>` with
  `show_modal`, `show`, `close` and `request_close`; popovers; `<select>`,
  date, time, color, number, range and file fields with their pickers; images
  with `load`, `error` and alternative text; list markers; `Node` for walking
  text and elements.
- **Graphics:** inline SVG with text, gradients, masks, clips and markers; SVG
  files as images; `<canvas>` with a 2D context, `OffscreenCanvas`,
  `ImageBitmap`, and PNG and JPEG export.
- **Input:** Pointer Events, click counting, keyboard scrolling, text
  selection, drag and drop, access keys, context menus, `Event::key`, `code`
  and `location`.
- **Frames and observers:** `request_animation_frame`, `ResizeObserver`,
  `match_media`, `resize` and `visibilitychange`.
- **Windows:** icons, size limits, maximize, minimize, fullscreen and
  decorations; opening URLs and app folders.
- **Screen readers:** roles, names and states from HTML and ARIA, through
  AT-SPI on Linux and UI Automation on Windows.
- **Components:** more than forty shadcn/ui components, from accordion to
  tooltip. A `dark` class or a changed custom property restyles them in place.
- **CLI:** the `shadcn` template; `div build` writes the third-party notices;
  `div doctor` checks more of the machine.
- **Tests:** queries by role and label, display scales, prepared answers for
  file dialogs, window size and visibility, key presses and drags.
- **Examples:** `editor`, `markdown`, `chart-dashboard`, `canvas-board`,
  `canvas-game`, `motion`, `components-gallery` and others.
- **C ABI:** `divui_document_element`, two `display` constants and 144
  constants for style properties. No export was removed, and existing numbers
  are unchanged.

### Changed

- Above a display scale of 1, pages are laid out in device pixels, as Chrome
  does (RFC 0011). Boxes and text can move by up to a device pixel.
- After a change, Div restyles, lays out and repaints less of the page than
  before. What still needs a full pass is in the records of
  [incremental layout](docs/progress/2026-12-25-incremental-layout.md) and
  [frame cost](docs/progress/2026-12-25-frame-cost.md).
- On Linux an installed font name stands for the family that Fontconfig ranks
  first, and fonts without TrueType or CFF tables, such as Type 1, are not used.

### Known limits

See [status](docs/status.md#known-limits).

## 0.2.0 — internal, never published

A number from before the first public version. The crates had it until
0.1.0-alpha.1.

- Converged the Rust framework, headless renderer, C ABI, and Linux runtime on
  the retained pure-Rust Div engine.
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
