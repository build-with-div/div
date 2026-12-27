# Website: the home page in the look of the features page

26 and 27 December 2026.

The home page opens and closes with the blue band of `/features/`. The example app stands in the band with
dimension lines around it, each with the declaration in the scene's source that makes the length. The card next to
its code has one too. Below the six features is the mosaic of the feature list with its count, read from the same
data as `/features/`. The parts between the bands are divided by lines instead of boxes and gray backgrounds.

- Every claim, link and picture description of the page before is still there. Gone are four small labels above
  headings, the label "Result" and a drawn title bar around the app. Two sentences are worded differently: the
  status of the alpha, and "Drawn by Div from this code", since the code is not on the left on a phone.
- New on the page: the count of features and their states, and the labels of the dimension lines.
- No new script and no new dependency.
- On a phone the result comes before the long code, and the app shows its left part at a readable size. Up to 900px
  the squares have the full width, so that their outlines stay sharp.
- The app's picture (about 200 kB) is loaded for the current theme only. Before, both were.
- With forced colors (high contrast themes) the squares and the dimension lines stay visible.

Verify, in `site/`: `npm test`, `npm run check-reference`, `npm run build`. `scripts/home.test.mjs` compares the
dimension lines with `showcase/src` and the PNG sizes, and reads the squares back from the mosaic.

Looked at in Chrome 147.0.7727.50 on Linux, headless, from the built site:

- 390, 768 and 1440px, light and dark: nothing is wider than the page, every label of a dimension line fits between
  its ends, and text on a plain background has a contrast of at least 4.5:1.
- 320, 360, 641, 901, 1024 and 2200px: nothing is wider than the page either.
- Forced colors, reduced motion and scripts turned off.
- The rules of `/features/` are the same as before; those that both pages use moved to `blueprint.css`.

Named gaps:

- No screen reader was used, and no other browser than Chrome.
- `flex-grow: 1` labels are checked to be in the source of the scene, their lengths only through the sidebar, the
  padding and the gap next to them.
- The code next to the card scrolls sideways in windows below 1152px.
