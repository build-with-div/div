# style-facts-v1: CSS property facts from pinned Chrome

9 December 2026. Tool: `tools/oracle/style_facts/`. Data: `tests/fidelity/fixtures/style-facts-v1/`.

## What it records

For each CSS property, the oracle records what Chrome 147.0.7727.50 on Linux reports:

- whether it knows the name;
- the computed value of `initial`;
- whether the property is a longhand, a shorthand or an alias, from what `prop: initial` sets;
- whether a longhand is inherited (shorthands are labelled `shorthand`, since their longhands can differ);
- for each candidate keyword and type sample: whether `CSS.supports` accepts it, its specified-value serialisation, and its
  computed value.

The method and the field definitions are in the tool's README. This is a black-box measurement. It makes no claim about how
Chrome implements any of this.

## Inputs

All inputs are mechanical:

- **Names:** from `getComputedStyle` enumeration, plus the propdef tables of a local specification pack.
- **Keywords:** from those tables' value grammars, with `<type>` and `<'property'>` references expanded through the pack's
  productions.
- **Type samples:** one fixed value per basic data type.
- **Fixed words:** the CSS-wide keywords and three nonsense tokens. They're negative controls only where the grammar has no
  `<custom-ident>`: Chrome accepts `qqnotakeyword` wherever a `<custom-ident>` is allowed, so "accepted" can mean "matched
  `<custom-ident>`".

The pages in the pack were chosen by hand. Given the pack, no list was chosen by hand, and no Div source file was read to build
the inputs.

The pack used 42 W3C pages. They're listed in `candidates.json` and `chromium-linux.json` with URL, final URL, file name, date,
sha256, licence and licence basis:

- 41 pages are under the W3C Software and Document License. For SVG 2's text chapter, that's as stated on the SVG 2 cover page.
- CSS 2.2's tables chapter is under the W3C Document License, as stated on the CSS 2.2 cover page.

The derived keyword lists come from those specifications.

## Author

The author of this tool has read Div files that are being reimplemented independently. That doesn't affect the output: the
inputs are mechanical, and the output is Chrome's. A fresh reviewer who hasn't read those files reviews the tool.

## Run

Two runs were made with the committed tool at `9351fa7`, each in its own namespace from
`unshare --user --map-current-user --net`:

- **Identity:** the current user. Chrome refuses to run as root with its sandbox on.
- **Loopback:** left down.
- **Chrome:** the binary's sha256 is checked against the pinned value before any run, and each run checks that
  `Browser.getVersion` reports `Chrome/147.0.7727.50` (revision `@5a40bc538bcbf1b9f4010f026d38a8afa2821905`). Chrome runs
  headless with `--remote-debugging-pipe`, a fresh profile, `--window-size=800,600`, and background networking, component
  updates and sync turned off. No `--no-sandbox` flag is passed.

| Check | Run 1 | Run 2 |
| --- | --- | --- |
| Network devices | `lo` only, down | `lo` only, down |
| Connect to 192.0.2.1:80 | `ENETUNREACH` | `ENETUNREACH` |
| Chrome exit | 0 | 0 |
| Recorded problems | none | none |
| Fonts seen through fontconfig 2.17.1 | 90, list sha256 `a21e2c0c…35bc` | the same |
| `serif` / `sans-serif` / `monospace` | DejaVu Serif / DejaVu Sans / DejaVu Sans Mono | the same |
| `results.json` sha256 | `0ee537f1…5126` | `0ee537f1…5126` |

A second capture from the committed `candidates.json` (`capture.py run --candidates`, no spec pack) made two more runs with the
same `results.json` and a byte-identical `style-facts-v1.json`. All four runs were on one machine.

| Hash | sha256 |
| --- | --- |
| Chrome binary | `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848` |
| `results.json` (all four runs) | `0ee537f1aca8c3ab0a5358ce72b1b151023a0e6207e62a5daa0262eb037b5126` |
| `report.json` | `54b6cfed9c5311d6d2b840424267cfa0a1d1aae16ae7692d61cd904c2638198f` |
| `chromium-linux.json` | `739c40a1f5604c0548fdf12a1be91e646862eb2d711b1a39690dc8ed6461b263` |
| `candidates.json` | `3c36dc28285339bc30bce7cc4a1061587e86a344710304e3584c1f30285eec37` |

The network namespace blocks network sockets only. Host Unix sockets with a filesystem path stay reachable, because the
filesystem is shared; the logged count of 0 is the new namespace's own `/proc/net/unix`.

The capture doesn't show whether Chrome's sandbox was active. It shows only that no `--no-sandbox` flag was passed and that
Chrome started as a non-root user.

## Results

| Count | Value |
| --- | ---: |
| Properties recorded | 567 |
| Enumerated by `getComputedStyle` | 456 |
| Enumerated, but defined on no pack page | 157 |
| `CSS.supports(prop, "initial")` true | 522 |
| Named by the spec pack but unknown to Chrome | 45 |
| Longhands / shorthands / unknown | 451 / 71 / 45 |
| Keyword and fixed-word facts | 6,454, of which 4,056 accepted |
| Properties accepting the control `qqnotakeyword` (as `<custom-ident>`) | 23 |
| Inherited: `true` / `false` / undetermined / `shorthand` | 73 / 194 / 229 / 71 |
| Undetermined properties defined on no pack page | 156 of 229 |

## Limits

- Linux Chrome only, at scale 1. Computed and specified values only.
- Where values match, computed values can't tell `inherit` from `unset` or `revert`.
- Platform-dependent values are this machine's Linux values: initial values such as fonts and system colours, and keyword
  facts such as `font: caption`, which computes from the system font. The font configuration above is recorded in the output.
- The pack is a hand-chosen set of 42 used pages. Properties outside it, such as `z-index`, `orphans`, `fill`, the `stroke-*`
  properties, `quotes` and `color-scheme`, get no keyword candidates or samples, which is why most undetermined properties
  are undetermined.
- Keywords that a specification defines only in prose aren't candidates. Named colours and `<absolute-size>` are examples.
- "Accepted" can mean "matched `<custom-ident>`".
- Inheritance stays undetermined when no accepted keyword or sample separates the parent from an `initial` sibling. One
  example: border widths compute to 0 while `border-style` is `none`. Shorthands are labelled `shorthand`; for example
  `text-box` is a shorthand, and its longhand `text-box-edge` is inherited. `all` is classed as a shorthand by name,
  because `element.style` lists it as itself. A property whose `initial` sets one other name would be `sets_one_other`,
  since an alias and a one-longhand shorthand look the same there; none occurs in this capture.
- Byte-identity is shown for runs on one machine.

## Reproduce

```sh
python3 tools/oracle/style_facts/capture.py run --chrome <chrome-linux64/chrome> --spec-pack <pack> --out <empty dir>
python3 tools/oracle/style_facts/capture.py run --chrome <chrome-linux64/chrome> \
  --candidates tests/fidelity/fixtures/style-facts-v1/candidates.json --out <empty dir>
python3 -m unittest tools.oracle.style_facts.test_style_facts
```

The unit tests (25) check that the committed report matches the committed scripts, page, candidates, sources, limits and
pinned Chrome. They pass on Windows and in WSL at this head.

The pack's `SOURCES` sha256 is `94df62c3c2a08671167bee9624198d6f8bd2084b1ef992b0183dd4f34584eca0`. Its css-position-4 row
once gave the licence URL as the basis; it now uses the stated-on-the-page form, as the page states the licence with a
link to it. Each page is checked
against its own hash.
