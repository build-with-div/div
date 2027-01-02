# Status

A short snapshot of the repository on 30 December 2026, for the first public
version, 0.1.0-alpha.1. The
[alpha plan](alpha/plan.md#alpha1-definition-16-november-2026) lists every
item of alpha.1 with the test or record behind it. Dated records of single
changes are in [progress](progress), and
[progress/tracks](progress/tracks/README.md) has one file per track.
Each feature with its state is in [the website's list](../site/src/data/features.mjs).

| Area | State |
| --- | --- |
| Pages and styles | Elements with HTML's names and behavior, written in Rust, an optional browser style sheet (`StylePreset::BROWSER`), and style sheets with the cascade, layers, custom properties, media, container and feature queries, `@scope`, pseudo-elements, transitions, animations and scroll timelines. Sheets compile in `stylesheet!` or are read at run time (`StyleSheet::from_css`). |
| Layout and paint | Block, inline, flex, grid with subgrid, tables, columns, writing modes, positioned boxes, anchor positioning and a top layer. Pages for printing, as a PDF file or pictures ([RFC 0024](alpha/rfcs/0024-printing-and-pdf.md)). Above scale 1 a page is laid out in device pixels ([RFC 0011](alpha/rfcs/0011-device-pixel-layout.md)). |
| Graphics | Inline SVG with text, pictures and HTML (`foreignObject`), SVG files as images, animated GIFs, `<video>` for frames that the app decodes, and `<canvas>` with a 2D context, `OffscreenCanvas` and `ImageBitmap`. |
| App framework | `view!`, `#[component]`, signals and effects, lists without wrapper elements, long lists with elements only for the rows in sight, error boundaries, typed events, forms, text selection, editing in fields and in `contenteditable`, touch scrolling, drag and drop, input methods; several windows with state and icons, menus, file dialogs, a tray icon, notifications, a clipboard with formatted text, async tasks, an HTTP client and WebSockets. |
| Platforms | Linux (X11, XWayland on Wayland desktops, AT-SPI) and Windows (Win32, DirectWrite text, UI Automation), both on x64 and [ARM64](progress/2026-12-30-arm64.md). ARM64 is newer: its tests pass, and the [demos, the finished Skia and new projects](progress/2026-12-30-arm64-packaging.md) are built and tried on ARM64 machines, but the pages have not been compared with Chrome there. [macOS](macos.md) on Apple silicon (AppKit, CoreText text, Metal, VoiceOver's accessibility interface): the repository's tests pass on an M5 with macOS 26.6.2, and [text, controls, scrollbars, keys and selections are compared with Chrome](macos.md#compared-with-chrome-on-a-mac) on the same Mac ([record](progress/2026-12-31-macos-support.md)). The census has not run there. |
| Components | shadcn/ui designs with Radix behavior in `div-components`, from accordion to tooltip. They follow the page's theme through custom properties. The [component prelude](progress/2026-12-29-everyday.md#dialog-imports) provides styled tags and state types. Controls [create their own state](progress/2026-12-29-everyday.md) when the app omits it. Debug builds warn about [missing change callbacks](progress/2026-12-29-everyday.md#controlled-properties). Text fields can [bind a signal](progress/2026-12-29-everyday.md#text-properties) with `value`. |
| CLI | `div new` with three templates, `div dev` (rebuild and restart; a changed CSS file shows in the running app without either), `div build` (with third-party notices), `div skia` (a finished Skia, or why it is compiled) and `div doctor`. |
| Tests for apps | `TestApp`: input, queries by text, role and label, display scales, prepared file dialogs, and pixel snapshots. |
| C ABI | 165 `divui_*` exports in `include/divui.h`; C and C++ consumers in `examples/c`. |

## Measured against Chrome

All numbers compare whole pages with Chrome for Testing 147.0.7727.50, pixel
by pixel, with no tolerance. Above scale 1 Chrome runs at real zoom
([RFC 0010](alpha/rfcs/0010-real-zoom-oracle.md)).

| What | Before | Latest |
| --- | --- | --- |
| Census: 5,932 pages in ten CSS areas | Commit `0302d842`, 10 December 2026: 5,893 exact at 1x, 2,183 at 1.25x, 3,065 at 1.5x and 5,159 at 2x; 16,300 of 23,728 together | Commit `41718981`, 29 December 2026: 5,882, 5,590, 5,690 and 5,769 exact; **22,931 of 23,728** together ([record](progress/2026-12-29-comparison.md)) |
| CSS Grid coverage: 1,051 pages | Same commit: 585, 185, 222 and 500 exact; 1,492 of 4,204 together | Same commit: 936, 906, 924 and 933 exact; **3,699 of 4,204** together |
| Components at rest against shadcn/ui: 84 pages with nine simple components and the fonts | Commit `5c227193`, 26 November 2026: 61 of 336 exact ([per component](progress/tracks/components.md#results)) | Commit `245909e0`, 26 December 2026: **251 of 336** exact |
| Components in use: the same nine and Dialog | 286 of 920 exact, before the repairs of 25 December | 29 December 2026, **660 of 920** exact, 56 pictures closer ([record](progress/2026-12-29-popup-text.md#component-comparisons)) |
| Ten components with a popup, each closed and open | 19 of 160 exact, before the same repairs | 29 December 2026, **97 of 160** exact, 76 pictures closer |

What the three rows about components cover:

- **At rest:** badge, button, card, checkbox, input, label, separator, switch and
  tabs. The other components have tests, but no such comparison.
- **In use:** 465 of 648 pictures are exact when a component is hovered,
  pressed, disabled or focused by the keyboard. Of the other 272 pictures
  showing the same pages at rest, 195 are exact.
- **Popups:** alert dialog, context menu, dialog, dropdown menu, hover card,
  menubar, popover, select, sheet and tooltip. 72 of 80 closed pictures and
  25 of 80 open pictures are exact. The [text, backdrop and static focus
  changes](progress/2026-12-29-popup-text.md#component-comparisons)
  brought differing pixels in open pictures down from 1,113,005
  to 20,328 at `2cdf2a113`. All but the four Tooltip pictures at 1×
  and 2× improved. No picture got worse in either component comparison.
  Only Menubar at 1.25× and 1.5× still differs by more than 20 levels.
  The separate smoothing test matches Chrome on **1,344 of 1,344 lines**
  at four scales on Windows and Linux at `bbf779465`.

The per-area numbers on the site's support page, from
[`support.json`](../site/src/data/support.json), are older than most of the
work this page describes, above all layout in device pixels, which was written
for the scales above 1. 48 pictures on 20 pages were exact on 10 December and
are not now. 46 of them show Div's own sign for a broken image.

The whole test suites last ran on 30 December 2026, at `10abb099`: 12,740
tests passed on Linux and 12,694 on Windows, and none failed.

The components were measured before the last features of 0.1.0-alpha.1 were
merged. The census and CSS Grid numbers include most of them.

## Known limits

- **Drawing.** Windows and Linux windows open on the processor. Auto prepares
  Vulkan 1.1 in the background when drawing takes a sustained share of
  frame time or one large repaint takes over 8 ms. Small animations can
  stay on the processor. Separate native popups and the comparisons stay on
  the processor. The [drawing checks](progress/2026-12-29-gpu-drawing.md)
  found small text differences and different coverage on rounded edges.
  Scrollbar samples matched. In seven hidden Windows launches per mode,
  Auto and forced software both reached first presentation in about 46 ms
  and used about 12.4 MB of private memory at rest. A 150 ms button hover
  stayed on software at 13.2 MB. On an RTX 3090, replaying a picture on the worker
  reduced one measured switch from 26.4 to 13.6 ms between frames. The
  driver retained most of its memory after release. Linux tests used a
  software Vulkan driver. Moving between graphics cards remains unverified.
- **Text fields** have a [right-click editing menu](progress/2026-12-29-field-menu.md).
  Spell checking is missing.
- **Editable text:** a `contenteditable` element takes typing, Enter, deletion,
  plain and formatted text from the clipboard, undo and input methods
  ([keys](progress/2026-12-26-editing-host-keys.md),
  [clipboard](progress/2026-12-27-formatted-clipboard.md)). Commands that format
  text, such as Ctrl+B, are missing.
- **Fonts on Linux:** `serif`, `sans-serif` and the other generic names give the
  font that the system prefers, which can differ from Chrome's
  ([record](progress/2026-12-28-linux-font-choice.md)).
- **Images:** no WebP, AVIF, BMP or ICO. `<video>` shows the frames an app
  decodes; there is no decoder, no player and no audio.
- **SVG:** HTML in an SVG file that is shown as a picture is not drawn, and
  text in an SVG cannot be selected.
- **Touch:** a finger scrolls and flings the page
  ([record](progress/2026-12-25-touch-and-caret.md)). Pinch zoom and the
  context menu of a long press are missing.
- **Native controls:** the look of open pickers and lists is Div's own,
  because headless Chrome does not show them.
- **Wayland:** Div has no Wayland windows of its own yet. On a Wayland desktop
  its windows run through XWayland, which must be installed; without it an app
  stops with an error that says so. At fractional display scales a desktop may
  scale such windows itself, so they can look less sharp than on X11
  ([record](progress/2026-12-26-linux-without-plasma.md)).
- **Screen readers.** [Six demos were compared with Chrome for Testing
  147.0.7727.50](progress/2026-12-29-screen-readers.md#third-hosted-trial).
  NVDA 2026.3.3 on Windows Server 2025 read the repaired dialog fields
  and Todo focus, but omitted invalid state and called switches toggle
  buttons. Orca 46.1 on Ubuntu 24.04 read window names but stopped
  announcing controls after a gallery dialog closed. Narrator on Windows 11
  read the names, states and descriptions of the
  [controls in two demos](progress/2026-12-29-typing.md#narrator).
- **Input methods.** [Japanese and Chinese typing](progress/2026-12-29-typing.md)
  works with real keys in inputs, text areas and `contenteditable` elements
  on Ubuntu 24.04 and Windows Server 2025. Korean is untried.
- **Large pages** can still spend a frame or more on layout and hit testing.
  Rows can share computed styles. The log viewer also limits how many elements
  it keeps ([measurements](progress/2026-12-29-style-cost.md)).
- **API:** it changes without notice from one alpha to the next. The
  [changelog](../CHANGELOG.md) lists the breaking changes.

More known differences are named in the record of each change and in
[unsupported features](v02/unsupported-features.md).

## Whose code is in it

Div is licensed under [Apache-2.0](../LICENSE). Parts of its layout, style, text
and drawing code are ported from Chromium and other projects under their own
permissive licences. [NOTICE](../NOTICE) names every ported file with its source,
and [LICENSING.md](../LICENSING.md) has the rules.
