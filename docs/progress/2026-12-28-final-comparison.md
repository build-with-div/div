# Comparison with Chrome for alpha.1 (28 December 2026)

Whole pages against Chrome for Testing 147.0.7727.50, pixel by pixel, no
tolerance. Above scale 1 Chrome runs at real zoom
([RFC 0010](../alpha/rfcs/0010-real-zoom-oracle.md)). Every page gave a
picture on both sides (0 errors). This replaces the
[numbers of 26 December](2026-12-26-final-comparison.md).

| Set | 1x | 1.25x | 1.5x | 2x | Together | At `a29554cf`, 26 December | At `d9afde67`, 10 December |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Main set, 5,932 pages | 5,882 | 5,586 | 5,690 | 5,768 | 22,926 of 23,728 | 22,860 | 16,300 |
| CSS grid, 1,051 pages | 930 | 900 | 918 | 927 | 3,675 of 4,204 | 3,671 | 1,492 |

- **Commit:** `64e656ec`. The measured build differs from it in the page list
  of the comparison tool, version 35 instead of 36, and in the recorded hash of
  one font that only a unit test reads. A stored Chrome picture is found by a
  key that contains both. No shipped code differs.
- **After it** came documentation and one comment in a test.
- **Against 26 December:** 66 pictures on 21 pages of the main set and 4 on
  one page of the grid set became exact. None was lost.

| Area of the main set | Exact | Pictures |
| --- | --- | --- |
| Floats (`css2_floats`) | 638 | 656 |
| Backgrounds and borders (`css_backgrounds`) | 3,192 | 3,380 |
| Box model (`css_box`) | 348 | 348 |
| Fragmentation (`css_break`) | 4,834 | 4,976 |
| Display (`css_display`) | 311 | 336 |
| Flexbox (`css_flexbox`) | 5,561 | 5,660 |
| Columns (`css_multicol`) | 3,007 | 3,080 |
| Overflow (`css_overflow`) | 1,931 | 2,068 |
| Positioning (`css_position`) | 767 | 800 |
| Sizing (`css_sizing`) | 2,337 | 2,424 |

## Exact on 10 December and not here

48 pictures on 20 pages of the main set. On 18 of the pages, 46 pictures, only
Div's own sign for a broken image differs, which is intended
([broken images](2026-12-25-broken-image.md)). The other two have an entry in
[the record of the lost pages](2026-12-27-lost-pages.md#named-gaps):

| Page | Scale (pixels that differ) |
| --- | --- |
| `css2_floats/crashtests_firefox-bug-1906768` | 1x (3,840 px) |
| `css_break/rounded-clipped-border-ref` | 2x (37 px) |

## Tests

The whole test suites at `64e656ec`: 12,200 tests passed on Linux and 12,162 on
Windows, and none failed.

## What this doesn't show

- The pages use test fonts for every element, so they hardly reach the choice
  of an installed font by a generic name. That choice has
  [its own record](2026-12-28-linux-font-choice.md).
- Pages at rest only: no input, no animation in progress, no open menus.
- Areas outside the two sets, such as SVG files, canvas and components, have
  their own comparisons ([status](../status.md#measured-against-chrome)).
