# Unsupported features

What Div does not do today, 29 December 2026. The file ships in the native SDK
as `UNSUPPORTED.md`. It lists what an app author would look for; the smaller
differences from Chrome are named in the record of each change in
[`docs/progress`](https://github.com/build-with-div/div/tree/main/docs/progress)
and in the tests that pin them. The earlier list, with the checkpoints of
October and November 2026, is in this file's Git history.

## By design

- JavaScript. Div never runs a script and has no script bindings, in any
  version. An app calls Rust methods and handles events with Rust callbacks. A
  browser operation that an app needs and that has no public Rust method is a
  gap, also when the matching browser test is written in JavaScript.
- Loading web pages: HTML documents, navigation, cookies, service workers and
  web storage. Views are written with `view!`, and CSS can be read from text.
- WebAssembly inside a document, and `<iframe>`.
- Cross-process rendering, or a browser's GPU process.

## Platforms and graphics

- Android, iOS and the browser. Div runs on Windows and on Linux with X11.
- macOS. The window code is written and compiles, but has never run on a Mac.
- Wayland windows of its own. On a Wayland desktop Div's windows run through
  XWayland, which must be installed; without it an app stops with an error that
  says so. At fractional display scales a desktop may scale such windows
  itself, so they can look less sharp than on X11.
- Vulkan, Metal and Direct3D presentation. A window is drawn by the CPU and
  shown through OpenGL or in software.

## Elements

- Playing video and audio. `<video>` shows the frames that the app decodes; Div
  has no decoder and no player
  ([RFC 0023](../alpha/rfcs/0023-video-frames.md)).
- Commands that format text in a `contenteditable` element, such as Ctrl+B.
  Typing, Enter, deletion, cut, copy, plain and formatted paste, undo and input
  methods work there.
- Images in the WebP, AVIF, BMP and ICO formats count as broken. A canvas asked
  for WebP gives PNG.
- HTML in an SVG file that is shown as a picture is not drawn; in an SVG written
  in the page, `foreignObject` and `<image>` are. SVG text cannot be selected.
- `appearance: base-select`. The open lists and pickers of native controls have
  a look of Div's own.

## Styles

- `:target` and the `::-webkit-` pseudo-elements of native controls are not
  matched.
- `StyleSheet::from_css` drops what it does not know, as a browser does, and
  lists it in its `DropReport`; `stylesheet!` refuses it when you build.

## Browser interfaces

- Pinch zoom, and a context menu from a long press. One finger scrolls and
  flings, and `touch-action` decides where.
- `MutationObserver`, the Web Animations objects,
  `requestIdleCallback` and workers.

## System

- Buttons and pictures in notifications, global shortcuts, camera, microphone
  and location.
- A print dialog. `Document::print` gives a PDF file or pictures.
- Installers, signed packages and automatic updates.
- Reloading markup or styles without a restart; `div dev` builds and restarts
  the app.

## Accessibility

- Tests compare roles, names and states with Chrome's accessibility tree.
  In the [first NVDA 2026.3.3 trial](../progress/2026-12-29-screen-readers.md#first-nvda-comparison),
  invalid inputs lacked the invalid state in UI Automation. The AT-SPI
  adapter also omits this state.
- The value of an ARIA slider can be stepped, not set, by a screen reader.

## Not qualified

These parts exist, and no release may claim them until they are measured:

- Exactness outside the pages that are compared with Chrome. The numbers for
  those are in
  [status](https://github.com/build-with-div/div/blob/main/docs/status.md#measured-against-chrome).
- Speed of any kind.
- Rasterizing with Skia's GPU backend, which must be chosen explicitly.
- Animations that go on while the UI thread is busy, and full layer semantics
  of `preserve-3d` and `backface-visibility`.
- Context loss on real graphics hardware.
- The C API as a packaged product: its examples are built and run by CI, but no
  SDK has been published.
