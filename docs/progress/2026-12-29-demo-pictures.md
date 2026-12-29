# Demos with their own fonts, and pictures of them in use (29 December 2026)

- **Fonts:** `chart-dashboard`, `markdown`, `canvas-board`, `motion`, `canvas-game` and `todo` register Geist, Geist Mono and Inter with
  `div_components::register_fonts`, as the other five demos of the release did. Text that these fonts lack still falls back to the system's fonts. In the
  gallery and in `motion`, Inter draws the signs that Geist lacks (the Command key's, a diamond).
- **Checked:** the first pictures are the same bytes with the system's fonts and with none at all: of all eleven demos on Windows, and of eight on Linux (not
  `notes`, `settings` and `log-viewer`). Left out is `markdown-page.png`, which is drawn as a browser draws the exported page, with the system's fonts.
  By eye the layouts are the same on both systems; the pixels are not, mostly at the edges of the text. A text in Greek, Japanese, Arabic and
  other scripts fell back to installed fonts in the Markdown editor; the Linux system had none for Japanese, Korean and Thai, and showed boxes.
- **Cost:** each of the six release programs grew by 496 to 499 KB on Windows; the three font files are 493 KB. The first frame comes 26 to 42 ms later
  (median of 20 starts of three of them, Windows, other work running), the time that decoding the three files takes; Inter is 17 ms of it.
- **Pictures:** `site/src/assets/showcase/demo-*.webp`, with a still `.png` each: chart dashboard 685 KB, gallery 268 KB, sign-up form 233 KB, Markdown
  editor 265 KB. Frames of the demos themselves, driven by `TestApp`, in a build that finds no system font. A script added the pointer; neither is in the repository.
- **Repaired on the way:** the sign-up form now scrolls to its answer in a low window; the effect ran before the answer was shown. `motion` keeps the page
  height it had, with a line height of 1.15.
- **Named gap:** when a form is refused, `FormState` gives the first wrong field the focus but does not scroll to it, because `Element::focus` does not scroll.
  A browser does.
- **Verify:** `cargo test -p chart-dashboard -p markdown -p canvas-board -p motion -p canvas-game -p todo -p components-gallery -p signup`.

## Sources

Original work.
