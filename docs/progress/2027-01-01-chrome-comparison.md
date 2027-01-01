# Chrome comparison for the alpha preview, 1 January 2027

**None of the 28,224 Div pictures changed** between the 29 December
revision and the measured revision when built and tested together.
Against Chrome, 26,771 pictures matched every pixel. The other 1,453
pictures differ on 622 pages. Zero pages failed to render.

## What was measured

The [paired run](https://github.com/build-with-div/div/actions/runs/53179767985)
compared `ca2dacb8c20ee38662157cae9c4477d0cd3c5e03` with
`37167f8ac368a2c6ca4ea87c42fb961e5845e392` on Linux x64. The workflow
built the renderer at each commit. Each of seven jobs captured fresh
Chrome for Testing 147.0.7727.50 pictures for its cases, then checked the
other revision against the same browser pixels. The counts use
[real zoom above 1×](../alpha/rfcs/0010-real-zoom-oracle.md), matching fonts
and zero tolerance. A picture is one page at one viewport and scale.

| Exact pictures | 800×600 at 1× | 1280×720 at 1.25× | 1920×1080 at 1.5× | 375×667 at 2× | All profiles |
| --- | ---: | ---: | ---: | ---: | ---: |
| Main CSS suite, 5,932 pages | 5,858 | 5,567 | 5,666 | 5,747 | 22,838 / 23,728 |
| CSS Grid, 1,053 pages | 936 | 906 | 924 | 933 | 3,699 / 4,212 |
| HTML dialog, 71 pages | 60 | 58 | 60 | 56 | 234 / 284 |

The [support tables](../../site/src/data/support.json) count a page once
for every CSS property or shorthand it writes. 232 of 405 names occur.
Adding the property rows would count some pictures many times.
Component comparisons have their own [dated results](../status.md#measured-against-chrome).

## What changed since December

The [29 December record](2026-12-29-comparison.md) reports 22,931 exact
pictures in the main set, **93 more** than the fresh run of that same
revision. Here is the breakdown. The December run used the version 35 page
list and a different recorded font hash for cache lookup. The January
runs used the version 36 manifest and fresh captures. These observations
do not establish the cause of the difference. The published December
counts remain historical evidence.

| CSS area | 29 December | Paired run, both revisions | Compared |
| --- | ---: | ---: | ---: |
| Floats | 640 | 640 | 656 |
| Backgrounds and borders | 3,193 | 3,189 | 3,380 |
| Box model | 348 | 348 | 348 |
| Fragmentation | 4,834 | 4,834 | 4,976 |
| Display | 311 | 303 | 336 |
| Flexbox | 5,561 | 5,546 | 5,660 |
| Columns | 3,009 | 2,957 | 3,080 |
| Overflow | 1,931 | 1,925 | 2,068 |
| Positioning | 767 | 759 | 800 |
| Sizing | 2,337 | 2,337 | 2,424 |

December Grid measured 1,051 pages. The full list includes the
[two former aborts](present-damage-a3-2026-12-10.md),
`grid-definition_grid-support-named-grid-lines-002-ref` and
`-003-ref`. Both now render and differ at all four scales on both
revisions. That accounts for eight more comparisons in the denominator.
The 71 dialog pages are reported separately.

### Variation across independent captures

The [earlier run](https://github.com/build-with-div/div/actions/runs/53167344107)
compared `bf151888` with the same December revision. Comparing both
January runs by suite, profile and case, all 28,224 Div RGBA hashes
agree. Four Chrome RGBA hashes differ across runs. All four pictures
differed from Div in both runs. Within each run both revisions used
identical Chrome pixels. This variation does not account for the 93
exact matches missing from the historical total.

| Case under `wpt/` | Scale | Changed Chrome pixels | Differences from Div, first run | Second run |
| --- | ---: | ---: | ---: | ---: |
| `html_dialog/top-layer-stacking-ref` | 1.5× | 2 | 37,271 | 37,271 |
| `html_dialog/top-layer-stacking.tentative` | 1.5× | 1 | 18,724 | 18,724 |
| `css_overflow/overflow-replaced-element-002` | 1.25× | 12 | 10,355 | 10,343 |
| `css_overflow/overflow-replaced-element-002-ref` | 1.25× | 20 | 10,363 | 10,343 |

### Two unresolved pictures from the December review

Of the [48 lost pictures](2026-12-27-lost-pages.md#named-gaps) relative
to 10 December, the earlier review attributed 46 to Div's broken-image
indicator. The other two still differ. The saved PNG pairs and pixel counts
agree between revisions at every profile.

| Test under `wpt/` | Different pixels at 1× | 1.25× | 1.5× | 2× |
| --- | ---: | ---: | ---: | ---: |
| `css2_floats/crashtests_firefox-bug-1906768` | 3,840 | 0 | 8,640 | 0 |
| `css_break/rounded-clipped-border-ref` | 25 | 15 | 36 | 37 |

- **Layout.** At 1× the first difference occupies the top 80 pixels.
  [Nested column balancing](../../crates/div-layout/src/multicol)
  makes room for five lines where Chrome fits four in the 66-column case.
- **Paint.** At 2× every difference at the clipped rounded corners is
  one channel level. The largest channel difference is four at 1.5×.
  The cause remains open for [paint](../../crates/div-paint). Keep the
  exact-pixel threshold.

## Limits and reproduction

The [procedure](https://github.com/build-with-div/div/blob/88ef99fd60c752c4a18995954788c8be2bc0f957/docs/progress/2027-01-01-alpha-census.md) partitions only the generated
test registrations to fit each runner. The independent checker verified
the build receipts, browser hashes and every case at all four profiles
exactly once per revision. It found zero changed Div frames, zero losses
of exact matches and zero pictures further from Chrome.

The underlying matrix commands returned 1 for differences. All four
main-suite reports also had incomplete [ownership records](../../tools/qualification/residual-ownership-v2.json).
Among the 451 differing main-suite pages, 450 have no ledger entry.
That is 889 of the 890 differing pictures. No new cause was inferred
from the CSS area. The comparison remains diagnostic (`qualified: false`).
It supports the alpha regression review for this pair only. Repeat it
on the frozen release source and investigate any change before publication.

With the comparison tools from the linked revision and the pinned Pillow installed, use a fresh output directory
and run these commands while the 14-day artifacts are available.

```sh
gh run download 53179767985 --pattern 'comparison-*' --dir out/paired
python tools/site/paired_support.py --artifacts out/paired --candidate 37167f8ac368a2c6ca4ea87c42fb961e5845e392 --date 2027-01-01 --output out/checked
git diff --no-index site/src/data/support.json out/checked/support.json
```

The two files had the same SHA-256,
`8910c0e648754a8648217670c57c5a9c47d01e3d08001d8899d999b45953bc4f`.
The original reports, exit codes and mismatched images are under
`comparison-*/{baseline,candidate}`. Inspect the two pages in groups 0
and 2 under `differences/<profile>/wpt/`. To reproduce after expiry, run
**Alpha Chrome comparison** again and use its new source revision and date.

## Sources

Original analysis of Div's test reports and the linked project records.
The counts contain no extra images from focused tests.
