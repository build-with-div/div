# Project website

The Div website includes a landing page, demo gallery, docs and components. It uses
[Astro](https://astro.build/) 7.3.8 and
[Starlight](https://starlight.astro.build/) 0.42.8, with Pagefind search.

It is not published yet. <https://div.build/> (`public/CNAME`) serves a
coming-soon cover instead, from `cover/index.html`, deployed to GitHub Pages
by `.github/workflows/site.yml`. The full site is still built and checked
on every pull request; see [Publishing](#publishing).

The project's name, domain and repository URL are set once, in
`src/lib/project.mjs`. Code samples use the names the code has on `main`
(`divui`, `div-cli`).

## Commands

Node 22.18 or later works locally (some dependencies ask for 22.23.4 and
print an engine warning on older 22.x); CI uses Node 24.22.1.

```sh
cd site
npm ci
npm run dev       # http://localhost:4321/
npm run build     # static site in dist/
npm run build:cover   # the coming-soon cover in dist-cover/
npm run preview   # serve dist/
npm run check-assets
npm run reference         # regenerate src/data/elements.json and tree.json
npm run check-reference   # fail if one of them is out of date (CI runs this)
npm test                  # the parser of the element table, the feature list and the home page's drawings
```

`dev` and `build` first run `scripts/sync-assets.mjs`, which copies Geist and
Geist Mono from `tests/fidelity/components/assets/fonts/geist/`, and the Div
wordmarks, favicons, web manifest icons and Open Graph image from `brand/`,
after checking the SHA-256 recorded in `scripts/assets.json`. When `brand/build.py`
changes an asset, update its digest there. `public/site.webmanifest` is
written by hand.

## Rust API reference

The site job builds rustdoc through the reusable API workflow, then
passes that run's extracted `api-reference` artifact to the site build.
To reproduce it locally, run the [Cargo command](../docs/CI.md#api-reference)
in the repository root and set `DIV_RUSTDOC` to the absolute path to
`target/doc` when running `npm run build` in `site`. The build checks
the links at `/reference/rust/` and copies rustdoc to `dist/api/` after
Pagefind finishes. Without this variable the guide shows the local
Cargo command only. A manual site run retains a `site-preview` artifact
for seven days. Neither the reference nor the preview goes into the cover.

## Publishing

GitHub Pages publishes one directory, named by `PAGES_DIR` in
`.github/workflows/site.yml`:

```yaml
PAGES_DIR: site/dist-cover   # the coming-soon cover
```

To publish the full site, change that one line to `site/dist`. Both are
built on every run either way, and only pushes to `main` deploy.

The cover is `cover/index.html`, a single page with the wordmark and
"Coming soon.", marked `noindex`. `scripts/build-cover.mjs` copies it into
`dist-cover/` with the favicons, wordmarks, Geist and `CNAME` (all from
where `scripts/sync-assets.mjs` put them after checking their digests),
and fails if the page refers to a file it does not copy or to any other
host. Its asset URLs are relative, so it also works at
`https://build-with-div.github.io/div/`.

## Colors

The accent is Div blue (`#266efb`), set in `src/styles/theme.css`. It has
4.46:1 on both backgrounds, so it is used for graphics only; text uses a
lighter tint in dark (`#518bfc`) and a darker shade in light (`#2161dd`),
each at least 4.5:1.

## Screenshots

Every app image on the site is drawn by Div, headless, and committed in
`src/assets/showcase/` as rendered. The site's build only reads them.
The separate Rust job builds the API reference.

| Path | What it is |
| --- | --- |
| `showcase/src/main.rs` | The scenes: the dashboard on the home page and the component tiles, light and dark, at device scale 2; then every docs example |
| `showcase/src/example.rs` | The card in the home page's code example, built from base elements; the page shows this file's source next to its render |
| `showcase/src/docs/` | The docs examples. `Example.astro` shows each file whole next to its render, `docs-<name>-light.png`. Those marked `browser` in `mod.rs` are drawn with `StylePreset::BROWSER`, and the page says so |
| `showcase/src/snippets/` | Code the docs show that cannot be drawn headless (windows, menus, dialogs, HTTP, tests), and `fragments.rs`, which holds the short inline fragments from the docs pages. Compiled, never shown on screen; `Snippet.astro` shows a file whole |
| `showcase/render.ps1` | Builds the renderer (and compiles its tests) with the CI Skia flags and the shared prebuilt Skia, and writes every scene and docs example (Windows) |
| `showcase/reference/example.html` | The same card as HTML, with Geist and a small reset that matches Div's lack of default styles |
| `showcase/capture.py` | Draws that page with the pinned Chromium through the components harness (Linux or WSL) |

The landing page and `/demos/` share `src/components/DemoGallery.astro`.
`src/data/demos.mjs` lists the apps and the smaller source examples. Each app
has a still PNG in `src/assets/showcase/demo-*`. Four also have an animated
WebP used by the repository's README, `docs/demos.md` and the release text.
The gallery defaults to stills for readers who ask for less motion.
The recorded frames come from the demo itself,
driven by `TestApp` without a window: the dashboard and the Markdown editor at
scale 1.5, the gallery and the form at 1.25. A script added the mouse pointer and
made the WebP; it is not in this repository. The demos bring their fonts, and the
recordings were made with the system's fonts switched off, so that no font of a PC
is in the pictures. Keep the dashboard under 700 kB and the others under 300 kB.

The seven other screenshots come from the packaged Rust demos. See the
[capture notes](../docs/progress/2026-12-30-demo-gallery.md) for the build,
sample data and steps to reproduce them.

```powershell
powershell -File site\showcase\render.ps1            # every scene and docs example
powershell -File site\showcase\render.ps1 app team   # some scenes
powershell -File site\showcase\render.ps1 docs       # only the docs examples
```

Every Rust sample on the site is compiled by a test. A page's inline fragment
has to be a part of a compiled file, white space aside: change
`showcase/src/snippets/fragments.rs` with the page, or
`crates/div-components/tests/site_page.rs` for `components.mdx` and
`docs/guides/shadcn.mdx`.

```sh
cargo test -p divui --features async,http,testing,dialog,menu --test site_pages --test element_pages --test guides
cargo test -p div-components --test site_page
```

`element_pages` holds what the element pages say about Div where no recorded
comparison with Chrome does. When it fails, a page has to change too.

```sh
python3 site/showcase/capture.py   # example-chromium-light.png
```

`showcase` is its own Cargo workspace, like `components/`, and uses only the
public `divui` crate and `div-components`.

## Generated tables

The Elements and Styling reference pages read tables generated from the
Rust source, so they list exactly what `main` supports.

| File | Written by | Checked |
| --- | --- | --- |
| `src/data/elements.json` (tags, kinds, default display, roles, input types) | `npm run reference` (`scripts/gen-reference.mjs`, which reads `divui` and `div-engine` source) | In CI, by `npm run check-reference`, which also fails if a tag in `tag_definition` produces no row (`npm test` covers the parser) |
| `src/data/tree.json` (shorthands, components, SVG elements, pseudo-classes and pseudo-elements, ARIA attributes: what `/features/` has to list) | `npm run reference`, which reads `div-style`, `div-components`, `div-paint` and `div-engine` source | In CI, by `npm run check-reference` |
| `src/data/properties.json` (370 style properties, their literal grammar, Rust types and setters) | `site/tools/style-table`, which runs `div-style`'s parser | The names in CI, by `npm run check-reference`, which compares them with `generated_properties.rs`. The rest locally: rerun it and commit when `div-style` changes, since site CI builds no Rust |

```sh
cargo build --release --locked --manifest-path site/tools/style-table/Cargo.toml
python3 site/tools/style-table/generate.py
```

`style-table` depends only on `div-style`, so it builds without Skia.

## The feature list

`/features/` lists every feature with its state. The list is data:

| File | What it holds |
| --- | --- |
| `src/data/features.mjs` | Everything written by hand: areas, groups, names, states, notes. HTML elements, CSS properties and components come from the generated tables, so only their groups and their exceptions are here |
| `src/data/support.json` | The [checked browser measurements](../docs/progress/2027-01-01-chrome-comparison.md) used for the support tables and summed by `src/lib/measurements.mjs` for the feature page |
| `src/data/measurements.json` | The separate shadcn/ui component comparisons, each with its date and commit |
| `src/lib/features.mjs` | Joins the list with the generated tables, checks it and counts. No count is typed anywhere |

To change a feature's state, move its name to another list of its group
(`works`, `partly`, `building`, `notYet`), or for an element, a property or a
component add it to the area's `partly`, `building` or `notYet` with a note.
A new element, property or component needs a group: run `npm run reference`
(and `site/tools/style-table` for a longhand), then `npm test` names what is
missing.

What the checks find:

- `npm run check-reference` fails when the generated tables no longer hold the
  names that are in the source: elements, longhands, shorthands, components,
  SVG elements, pseudo-classes, pseudo-elements and ARIA attributes.
- `npm test` and the build compare the page with those tables. They fail when
  one of these names is not on the page, when an entry that works names one
  that the tables do not have, on duplicates, on unknown states, and when an
  entry that partly works has no note.
- Components are matched by the start of their name: `DialogTitle` belongs to
  Dialog. A new component whose name starts like another one, such as
  `TableOfContents`, counts as a part of Table and needs an entry by hand.
- Everything else is kept by hand and compared with nothing: events, values,
  canvas calls, layout, windows and so on. A name in the source also does not
  prove an effect. A property can be read and then used by no code, so look for
  its use, or try it, before it is listed as working.

`find` in `features.mjs` holds other words that the search of the page finds
an entry by, such as "dark mode" for "light and dark".

`measurements.json` has the numbers of 25, 26 and 29 December 2026. When they are
measured again, replace them with their dates and commits.

## The home page

Home has the look of `/features/`: a band in Div blue, the squares, and thin
lines. What both pages share, the band's colors and the four signs, is in
`src/styles/blueprint.css`.

| File | What it holds |
| --- | --- |
| `src/data/home.mjs` | The six features, the component tiles, and the dimension lines around the two pictures |
| `src/components/Drawing.astro` | A picture drawn by Div with its dimension lines. They follow the picture at any size. On a phone the app shows its left part, at a size that can be read |
| `src/components/Mosaic.astro`, `src/lib/mosaic.mjs` | One square for each feature as an SVG of a few kB. The order, the states and the count come from the feature list, so they are always those of `/features/` |

A dimension line says which declaration in the source of the scene makes a
length, such as `width: 232px` for the sidebar. `from` and `to` are pixels of
the view. When a scene in `showcase/src` changes, `npm test` fails until the
line says what the source says.

Put a new part between two bands in a `<section class="hm-part">`; the line
above it is drawn by the styles. The page needs no script of its own: the
only ones are the theme switch, the copy button and the comparison slider.

## Content

| Path | Page |
| --- | --- |
| `src/pages/index.astro` | Home: the band with an example app, code and result, features and the count, components, the browser comparison, call to action (see [above](#the-home-page)); its styles are in `src/styles/home.css` |
| `src/pages/features.astro` | Features: every feature with its state, a search and filters (see [above](#the-feature-list)); its styles are in `src/styles/features.css` |
| `src/content/docs/docs/` | Introduction, getting started, rendering, roadmap, about |
| `src/content/docs/docs/concepts/` | Core concepts: views, elements, styling, layout, text and fonts, events and state, apps and windows |
| `src/content/docs/elements/` | The Elements reference: one page per element or group of tags |
| `src/content/docs/reference/` | The Styling reference: properties, values and units, selectors and state |
| `src/content/docs/docs/services/` | App services: windows, menus, dialogs, clipboard, HTTP, async tasks, testing, CLI |
| `src/content/docs/components.mdx` | The component library (secondary, built on the elements) |
| `src/content/docs/blog/` | Blog |
| `src/layouts/SitePage.astro` | The page around Home and Features: head, header (`SiteHeader`), footer (`SiteFooter`) |
| `src/components/` | `Shot` (a light and dark screenshot), `Compare` (the comparison slider), `CopyCommand`, `Icon` (Lucide), `HeaderLinks` (the docs header's links), `Example` and `Snippet` (docs code with its render, or compiled code alone), `ElementTable` and `PropertyTable` (the generated tables) |
