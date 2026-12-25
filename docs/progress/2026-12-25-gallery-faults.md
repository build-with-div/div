# Faults seen in the components gallery's pictures

25 December 2026.

- **Dark scroll bars.** Div already paints a native scroll bar in its
  scroller's used `color-scheme`; the gallery never set one. Its panels, its
  list and the root element now have the theme's. Chromium's frames of a
  light, a dark, an inheriting and a light-in-dark scroller at four scales are
  in `tests/fidelity/fixtures/fractional-edges-v1`.
- **Scroll bars at fractional scales.** Those frames showed the arrows and the
  thumb a device pixel off at scales 1.25 and 1.5, in both schemes. Their
  sizes now come from the thickness before it is rounded to whole device
  pixels, the shortest thumb rounds down, and the thumb's share is taken of the
  bar's whole-pixel length. All 60 frames of the fixture are exact.
- **Sidebar.** The trigger is the 28px `panel-left` button of shadcn's
  `sidebar.tsx`, no longer stretched across its column. The inset is
  `relative w-full flex-1 bg-background`, a group has no gap, and a group's
  label is the sidebar's text color at 70%.
- **Ellipsis.** Pagination and Breadcrumb show the `more-horizontal` icon, or
  the children they are given, which they ignored before.
- **Kbd.** `font-sans` is the theme's `--font-sans`; without the theme's
  variables a keycap takes the text's own face. It was `system-ui`.
- **Gallery.** Toasts are at the bottom right unless both themes show. Card,
  Collapsible, Radio Group, Scroll Area, Spinner, Textarea and Tooltip have
  clearer examples; Collapsible and Scroll Area are pictured open too.
- **Progress, unchanged.** Chromium also shows a faint column at the left of an
  empty bar whose width is not a whole number of pixels (`progress-empty`).

Verify: `cargo test -p div-components`, `cargo test -p components-gallery`, and
on Linux `cargo test -p divui --features async,http,testing --test
native_fractional_edges`.

The same pages in pinned Windows Chrome have the same scroll bar colors.

Named gaps: Windows Chrome draws the scroll bars' arrows as rounded,
anti-aliased triangles, Div the Linux ones on both platforms; a label beside a disabled control is not dimmed yet
(`peer-disabled:opacity-50`); lists that a dark panel's component adds to the
body have light scroll bars while both themes show; the gallery's collapsible
uses `chevron-down`, because `chevrons-up-down` is not bundled.
