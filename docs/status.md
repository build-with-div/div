# Status

A short snapshot of the repository on 25 December 2026, before alpha.1. The
[alpha plan](alpha/plan.md#alpha1-definition-16-november-2026) lists every
item of alpha.1 with the test or record behind it. Dated records of single
changes are in [progress](progress), and
[progress/tracks](progress/tracks/README.md) has one file per track.

| Area | State |
| --- | --- |
| Pages and styles | HTML elements with their behavior, an optional browser style sheet (`StylePreset::BROWSER`), and style sheets with the cascade, layers, custom properties, media, container and feature queries, pseudo-elements, transitions and animations. Sheets compile in `stylesheet!` or are read at run time (`StyleSheet::from_css`). |
| Layout and paint | Block, inline, flex, grid with subgrid, tables, columns, writing modes, positioned boxes and a top layer. Above scale 1 a page is laid out in device pixels ([RFC 0011](alpha/rfcs/0011-device-pixel-layout.md)). |
| Graphics | Inline SVG with text, pictures and HTML (`foreignObject`), animated GIFs, SVG files as images, and `<canvas>` with a 2D context, `OffscreenCanvas` and `ImageBitmap`. |
| App framework | `view!`, `#[component]`, signals and effects, lists without wrapper elements, error boundaries, typed events, forms, text selection, drag and drop, input methods; several windows with state and icons, menus, file dialogs, clipboard, async tasks and an HTTP client. |
| Platforms | Linux (X11, Wayland, AT-SPI) and Windows (Win32, DirectWrite text, UI Automation). No macOS yet. |
| Components | shadcn/ui designs with Radix behavior in `div-components`, from accordion to tooltip; they follow the page's theme through custom properties. |
| CLI | `div new` with three templates, `div dev` (rebuild and restart), `div build` (with third-party notices) and `div doctor`. |
| Tests for apps | `TestApp`: input, queries by text, role and label, display scales, prepared file dialogs, and pixel snapshots. |
| C ABI | 165 `divui_*` exports in `include/divui.h`; C and C++ consumers in `examples/c`. |

## Measured against Chrome

All numbers compare whole pages with Chrome for Testing 147.0.7727.50, pixel
by pixel, with no tolerance. Above scale 1 Chrome runs at real zoom
([RFC 0010](alpha/rfcs/0010-real-zoom-oracle.md)).

| What | Last published measurement | For alpha.1 |
| --- | --- | --- |
| Census: 5,932 pages in ten CSS areas | Commit `0302d842`, 10 December 2026: 5,893 exact at 1x, 2,183 at 1.25x, 3,065 at 1.5x and 5,159 at 2x; 16,300 of 23,728 together | **Waiting** for the final measurement |
| CSS Grid coverage: 1,051 pages | Same commit: 585, 185, 222 and 500 exact; 1,492 of 4,204 together | **Waiting** |
| Components against shadcn/ui: 84 pages | Commit `5c227193`, 26 November 2026: 61 of 336 exact ([per component](progress/tracks/components.md#results)) | **Waiting** |

The per-area numbers are on the site's support page, from
[`support.json`](../site/src/data/support.json). They are older than most of
the work this page describes, above all layout in device pixels, which was
written for the scales above 1. Until the final measurement runs, this page
makes no claim about the difference.

The whole test suites last ran together at `b823d0ee`: 11,273 tests passed on
Linux, none failed; on Windows 11,257 passed and three failed. The three were
documentation examples that overflowed the main thread's stack in a debug
build. They were repaired afterwards, and `headless_stack_budget.rs` pins the
stack such an example may use.

## Known limits

- **Text:** `contenteditable` takes focus but no typing. Text fields and the
  [editor example](../examples/rust/editor) have full editing.
- **Images:** no WebP, AVIF, BMP or ICO, and no video or audio.
- **SVG:** HTML in the SVG files that pictures show is not drawn, and pictures there only from `data:` URLs.
- **Native controls:** the look of open pickers and lists is Div's own,
  because headless Chrome does not show them. On Wayland they stay inside the
  window.
- **Screen readers:** roles, names and states are compared with Chrome's
  accessibility tree and read through UI Automation in a test, but no run with
  a real screen reader is recorded.
- **Speed:** nothing is published. Building lists of thousands of rows at once
  is known to be slow; show only the rows in view, as the editor example does.
- **API:** it changes without notice before alpha.1. The
  [changelog](../CHANGELOG.md) lists the breaking changes.

More known differences are named in the record of each change and in
[unsupported features](v02/unsupported-features.md).
