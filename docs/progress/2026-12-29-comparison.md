# Comparison with Chrome for alpha.1 (29 December 2026)

Whole pages against Chrome for Testing 147.0.7727.50, pixel by pixel, no
tolerance. Above scale 1 Chrome runs at real zoom
([RFC 0010](../alpha/rfcs/0010-real-zoom-oracle.md)). Every page gave a
picture on both sides (0 errors). This replaces the
[numbers of 28 December](2026-12-28-final-comparison.md); the features that were
merged last are in it.

| Set | 1x | 1.25x | 1.5x | 2x | Together | At `64e656ec`, 28 December | At `d9afde67`, 10 December |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Main set, 5,932 pages | 5,882 | 5,590 | 5,690 | 5,769 | 22,931 of 23,728 | 22,926 | 16,300 |
| CSS grid, 1,051 pages | 936 | 906 | 924 | 933 | 3,699 of 4,204 | 3,675 | 1,492 |

- **Commit:** `41718981`. The measured build differs from it in the page list
  of the comparison tool, version 35 instead of 36, and in the recorded hash of
  one font that only a unit test reads. A stored Chrome picture is found by a
  key that contains both. No shipped code differs.
- **Against 28 December:** 5 pictures on 5 pages of the main set and 24 on 6
  pages of the grid set became exact. None was lost.

- **Repeated at `ca2dacb8`,** the same day, with everything of pull request 242:
  Vulkan windows, typing, screen readers and the faster lists. All numbers of
  the first table are the same, and no picture became exact or was lost. The
  measured build differs from the commit in the same two places as above.

| Became exact | Scales |
| --- | --- |
| `css2_floats/float-nowrap-8` and `-9` | 1.25x |
| `css_backgrounds/box-shadow_box-shadow-blur-definition-001` | 2x |
| `css_multicol/multicol-reduce-000` and its reference | 1.25x |
| `css_grid/subgrid_orthogonal-writing-mode-003`, `css_grid/subgrid_repeat-auto-fill-005` and `-007`, each with its reference | all four |

| Area of the main set | Exact | Pictures |
| --- | --- | --- |
| Floats (`css2_floats`) | 640 | 656 |
| Backgrounds and borders (`css_backgrounds`) | 3,193 | 3,380 |
| Box model (`css_box`) | 348 | 348 |
| Fragmentation (`css_break`) | 4,834 | 4,976 |
| Display (`css_display`) | 311 | 336 |
| Flexbox (`css_flexbox`) | 5,561 | 5,660 |
| Columns (`css_multicol`) | 3,009 | 3,080 |
| Overflow (`css_overflow`) | 1,931 | 2,068 |
| Positioning (`css_position`) | 767 | 800 |
| Sizing (`css_sizing`) | 2,337 | 2,424 |

## Further from Chrome than on 28 December

These pages differed before, and more of their pixels differ now. No cause is
proven.

| Page | 1x | 1.25x | 1.5x | 2x |
| --- | --- | --- | --- | --- |
| `css_grid/alignment_self-baseline_grid-self-baseline-horiz-004-ref` | 25,696 to 29,286 px | 40,192 to 45,034 | 56,905 to 64,827 | 102,272 to 116,552 |
| `css_grid/alignment_grid-align-baseline-table-002` | 21,991 to 23,863 px | 33,979 to 36,497 | 49,028 to 53,211 | 87,964 to 95,452 |
| `css_grid/grid-items_grid-items-sizing-alignment-001-ref` | | | 53,980 to 54,077 | |
| `css_flexbox/select-element-zero-height-001` | | 3,226 to 3,228 | 5,786 to 5,796 | |
| `css_multicol/crashtests_float-multicol-crash` | | 88 to 92 | 114 to 122 | |
| `css_flexbox/select-element-zero-height-002` | | | 8,622 to 8,632 | |

## Exact on 10 December and not here

The same 48 pictures on 20 pages of the main set as in the
[record of 28 December](2026-12-28-final-comparison.md#exact-on-10-december-and-not-here).

## What this doesn't show

- The pages use test fonts for every element, so they hardly reach the choice
  of an installed font by a generic name. That choice has
  [its own record](2026-12-28-linux-font-choice.md).
- Pages at rest only: no input, no animation in progress, no open menus.
- The component pages were not measured again: 251 of 336 pictures were exact
  on 26 December, at `245909e0`.
- Areas outside the two sets, such as SVG files, canvas and components, have
  their own comparisons ([status](../status.md#measured-against-chrome)).
