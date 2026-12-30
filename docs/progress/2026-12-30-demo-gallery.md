# Demo gallery, 30 December 2026

The website track added [the gallery](../../site/src/pages/demos.astro),
[its shared previews](../../site/src/components/DemoGallery.astro) and
[the project list](../../site/src/data/demos.mjs). The first two apps also
appear on the [landing page](../../site/src/pages/index.astro).

## Images

The gallery serves the four existing README recordings and their stills from
[the showcase](../../site/src/assets/showcase/). The other seven PNGs show
the packaged apps from [the ARM64 build](https://github.com/build-with-div/div/actions/runs/52786179674)
at `8e002c17`. These are screenshots of that build, not new measurements
of the renderer or the public release.

On Windows 11 ARM64, check the package with the archive's SHA-256 file next
to it. Use an absolute output path because the programs run in that folder.

```powershell
python tools/release/package_demos.py check $archive --unpack (Join-Path $PWD 'out/frames') --render
```

All eleven first frames matched the saved SHA-256 values from the build's
local verification. An initial run with a relative output directory looked
for the files in the wrong place. The gallery uses the unmodified Windows
frames for Motion, Ember Catch and Todo.

For Notes and Settings, set `DIV_RENDER_PNG` to an absolute PNG path before
each run. Pass a separate sample folder to Notes and a sample settings file
to Settings. The settings are `name = Alex Morgan` and
`email = alex@example.com`. The notes are UTF-8 files numbered 1.txt to
5.txt. The first four contain these pairs of lines, in order.

```text
Books to read
The Art of the Book

Friday lunch
Meet at the market at noon

Color study
Cobalt blue and warm yellow

Gallery visit
Prints and drawings, second floor
```

The fifth file is the selected note.

```text
Studio open house
Saturday, 10 am to 4 pm

Before the doors open

- Hang the last three prints by the window
- Put the sketchbooks on the long table
- Pick up coffee and pastries

Maya will bring the flowers. Leave room by the door for the guest book.
```

The board and log start empty. Their PNGs are full client captures of the
Linux ARM64 programs under Xvfb in WSL, with `DIV_RENDERER=processor`, at
scale 1 on a 1500 by 1000 display. The log shows the default data with
Follow on after 100,006 lines. The count changes with time.

To reproduce the canvas drawing in the 1200 by 800 window, use the line tool
to draw three hexagons around (419,560), (781,560) and (600,247) in green,
orange and blue. Relative to each center the vertices are (0,-180), (156,-90),
(156,90), (0,180), (-156,90) and (-156,-90). Join the center to vertices two,
four and six. Draw a black ellipse from (550,406) to (650,506) and switch
back to Select. The app reports 28 shapes.

## Checks

From `site/` on Windows, `npm test` passed 28 tests, `npm run check-assets`
and `npm run check-reference` passed, `node scripts/check-guide-examples.mjs`
checked 42 examples and `npm run build` built 78 pages.

In local Chrome, the home page, gallery, docs and feature page fit at 19
widths from 320 through 1440 pixels. Gallery checks covered the two home
previews, four animated WebPs, stills and reduced motion, enlarging and
closing a preview, keyboard dismissal, the no-script fallback and the 28
source links against the local example directories. Other browsers and
downloading the public release were not tested.
