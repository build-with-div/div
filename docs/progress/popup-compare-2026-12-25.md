# Popups against shadcn/ui in the pinned Chrome (2026-12-25)

Item 5 of the components lane: the ten popup components (Dialog, Alert Dialog,
Sheet, Popover, Hover Card, Dropdown Menu, Menubar, Select, Tooltip, Context
Menu), each closed and open, light and dark, captured in the four census
profiles in the pinned Chrome 147.0.7727.50 and in Div; plus Dialog behavior
traces.

## How the reference was made

No npm runs on this PC. The temporary branch `components/popups-reference-tmp`
(commit 31482a1373400f108e3bdb739f8772eb63150150, never landed) has a workflow
that runs `npm ci --ignore-scripts` from the committed lockfile (SHA-256
1f1b02a5…cc906, unchanged) on a GitHub runner (ubuntu24 20261129.29.1, Node
22.18.0, React 19.3.1, radix-ui 1.8.1, Tailwind 4.3.5, tw-animate-css 1.4.0,
esbuild 0.28.2). The runner's Chrome 158.0.8127.88 only runs React and Radix:
`popups/build-popups.mjs` dumps each opened popup's markup, removes the
scripts, puts each Floating UI wrapper at the fixture's anchor (computed from
the trigger and shadcn's offsets, the same on both sides), turns animations
and transitions off and compiles Tailwind over the markup. Run 51830139086
uploaded only `pages/*.html`, `popups.css`, `manifest.json`,
`provenance.json` (SHA-256 0939ab66…2128f) and `traces-chromium.json`
(SHA-256 bf9fb768…c74e8). No script, bundle, package source or node_modules
came back.

## Results (Div at 3cca1fdf..this commit)

`reference_harness.py compare --pages out/component-popups-4/pages`: 19/160
exact. At 800x600@1 every closed page is exact except the dark Context Menu
area (531 faint pixels, none above 40). At 1.25, 1.5 and 2 the closed pages
differ by a few hundred text pixels, the same pattern as the committed
reference results for plain buttons (text at fractional zoom). Open, at 1x,
pixels above 40: Popover 7, Tooltip 34, Context Menu 6, Select 35,
Dropdown Menu 35, Hover Card 27, Menubar 91, Dialog 890, Alert Dialog 909,
Sheet 2285. The last three are the focus ring on the first button, which the
static page cannot show.

Fixed on the way: a Hover Card open from the start never showed
(`primitives/hover_card.rs`, now shown once mounted, test added). The
fixtures' popups used the default font because only `<main>` had Geist (the
render binary's body now carries the page font and line-height, as Chrome's
`html` does).

Behavior: `reference_harness.py trace --traces popup-traces.json
--chromium-snapshots out/component-popups-4/traces-chromium.json`, two
traces with 13 steps. Focus and `data-state` match at every step: Enter and
Space open, focus goes to Cancel, Tab wraps inside the dialog, Shift+Tab goes
back, and Escape, Cancel and the X return focus to the trigger. Three
structural differences remain:
- Div keeps the closed content mounted, so its trigger has `aria-controls`
  while closed (Radix unmounts the content).
- The open content is `<dialog open>` where Radix has
  `div role=dialog tabindex=-1`.
- Div has no overlay element, because the overlay is `::backdrop`.

## Named gaps

- Focus rings and animations: the static pages have neither. Animations are
  off on both sides, and Div is captured after a second of frames.
- Select: Div focuses and highlights the first option when nothing is
  selected; Radix focuses the content. The fix is
  `primitives/select.rs` (`.or(options.first())`), waiting for the
  component-props-and-button branch, which owns the select files.
- Command and Combobox: cmdk is not in the lockfile, so no runner reference.
- `reference/build.mjs` scans the generated HTML, where `&` is escaped, so
  `reference.css` lacks every `[&_svg…]` rule (the popup build fixed this
  with an unescaped class list). Regenerating `reference.css` needs npm on a
  runner.
- The traces use the runner's Chrome 158, not the pinned 147.

Results: `C:\div-out\w\popup-results-4` (`results.json`, `traces.json`).
