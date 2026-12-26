# Website: the home page in the look of the features page

26 December 2026.

The home page opens and closes with the blue band of `/features/`. The example app stands in the band with
dimension lines around it, each with the declaration in the scene's source that makes the length. The card next to
its code has one too. Below the six features is the mosaic of the feature list with its count, read from the same
data as `/features/`. The parts between the bands are divided by lines instead of boxes and gray backgrounds.

- Every claim, link and picture description of the page before is still there. Gone are four small labels above
  headings, the label "Result" and a drawn title bar around the app. Two sentences are worded differently: the
  status of the alpha, and "Drawn by Div from this code", since the code is not on the left on a phone.
- New on the page: the count of features and their states, and the labels of the dimension lines.
- No new script and no new dependency.
- On a phone the result comes before the long code, and the app shows its left part at a readable size.
- The app's picture is loaded for the current theme only. Before, both were.

Verify, in `site/`: `npm test`, `npm run check-reference`, `npm run build`. `scripts/home.test.mjs` compares the
dimension lines with `showcase/src` and the PNG sizes, and reads the squares back from the mosaic.

Named gaps:

- No screen reader was used, and no other browser than Chrome.
- `flex-grow: 1` labels are checked to be in the source of the scene, their lengths only through the sidebar, the
  padding and the gap next to them.
