# RFC 0024: Printing and PDF files

**Status:** Proposed on 27 December 2026. The first part is built: pages as
pictures and as a PDF file. The system's print dialog is open.

## Problem

An invoice, a report or a label is a document with pages. The web has all of
CSS for it: `@page` with the paper's size, margins and headers, break rules,
`@media print`. Without it an app has to draw every page by hand.

## Proposal

```rust
stylesheet!(paper {
    @page { size: a4; margin: 2cm; @bottom-right { content: counter(page) } }
    h2 { break-after: avoid }
    nav { @media print { display: none } }
});

document.adopt_stylesheet(&paper::SHEET)?;
let printed = document.print(&PrintOptions::default())?;
std::fs::write("invoice.pdf", printed.to_pdf("Invoice")?)?;
let preview = printed.pages[0].to_png()?;
```

`Document::print` lays the live document out a second time, for paper, and
gives back its pages. The window keeps its layout, scroll offsets and
`matchMedia()` answers. Nothing is sent anywhere: saving, a preview or a
printer is the app's part.

### Pages

- `@page` rules follow CSS Paged Media 3 and what Chrome 147 does with it:
  names from the `page` property, `:first`, `:left` and `:right`, the `size`
  descriptor, margins, border, padding and background of the page, and the
  sixteen margin boxes with their counters `page` and `pages`.
- Without a rule the paper and margins are those of `PrintOptions`.
- Media queries see the paper without the `@page` rules, as in Chrome.
- What is wider than the page makes the whole document smaller, up to one and
  a half times, as in Chrome. It is laid out in its own size and drawn smaller,
  so nothing in it moves.
- `PrintedPage` has the text that the page shows and its links, with their
  places.

### Page breaks

The document is laid out once, as long as it gets. A second step goes over the
finished boxes and moves what must not be cut to the next page, with everything
after it (`crates/div-layout/src/pages.rs`). A box that goes over a break is
one box still, cut by the edges of the pages. A table's header and footer are
repeated on each page (`pages/repeated.rs`), a cell over several rows is broken
for itself (`pages/row_spans.rs`), and a page takes out of the flow what it
shows (`pages/window.rs`).

The first version laid pages out as columns, with the code of multi-column
layout. Against Chrome's pages it got 103 of 461 cases wrong: breaks deep in
the document, pages of different heights and repeated table headers do not fit
into columns. The new step does not touch the layout of the screen.

### The PDF file

There were three ways, and the first is the one built.

1. **Skia's PDF writer.** It is in our build already: `pdf` is one of the
   default features of `skia-safe`, and no crate here turns those off. So it
   costs no other Skia build and no new dependency. A page is a recorded
   picture, and the writer turns it into text, shapes and embedded fonts.
2. **A writer of our own, from the display list.** It would need fonts cut to
   the letters used, gradients, blend modes, soft masks and images: months of
   work for what the first way has.
3. **The system's print dialog.** It is needed for a printer, not for a file,
   and is a part of its own (below).

Links can be followed: an address, and a place in the document such as
`#terms` (`crates/div-engine/src/print_links.rs`). The file has no tags for
screen readers and no outline yet. Skia's writer can take both; the document's
tree has to be handed over with them.

### The print dialog

A later step, one function for each system, which takes `PrintedDocument`:

- **Windows:** the dialog of `PrintDlgEx`, then the pages as pictures through
  GDI, or the document through the Print Document Package API.
- **Linux:** the print portal, `org.freedesktop.portal.Print`, which takes a
  PDF file and shows the desktop's own dialog.

Ctrl+P then opens it if the app asks for that.

## Affected tracks

- **Style:** `@page`, `page`, `page-break-*`, and `recto` and `verso` for the
  break properties. `page` has no row in the property schema: `auto` takes the
  parent's name, so the value inherits as a custom property does, and it is
  kept with those (`crates/div-style/src/custom_property/page.rs`). `recto` is
  read as `right` and `verso` as `left`; where a page ends is the same, and
  only the computed keyword is another. On the screen only `break-before` and `break-after:
  column` end a column now, and `avoid-page` avoids nothing there, as in Chrome
  (`tests/fidelity/fixtures/page-break-columns-v1`). Before, every value that
  forces a page ended a column too.
- **Layout and paint:** `pages.rs` with its folder and `page_raster.rs`. Which
  breaks count for columns is in `column_breaks.rs`.
- **Engine:** `print.rs`, `print_links.rs`, `printed_text.rs` and
  `page_boxes.rs`.

## What is missing

Each gap that a recording shows is a case in
`tests/fidelity/fixtures/print-v1/div-gaps.json` with its reason.

- Pages of different widths without a forced break between them, as with
  `@page :first { margin-left: 3in }`: the narrowest of them decides for all.
- Multi-column boxes longer than a page, and documents in a vertical writing
  mode.
- `box-decoration-break: clone` at a page break.
- `var()` in the `size` descriptor.
- The media features `color`, `update` and `overflow-block`, on a screen too.
- A float that reaches over the block after it is painted under that block's
  background, as on the screen.
- An outline that reaches over a page's end is not on the other page, where
  Chrome shows it.
- `print-color-adjust`: backgrounds are always printed.
- `page-orientation`, `marks` and `bleed` in `@page`.

## Migration

Nothing changes for an app that does not call `print`.
