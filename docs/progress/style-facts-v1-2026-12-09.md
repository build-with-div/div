# style-facts-v1: CSS property facts from pinned Chrome

9 December 2026. Tool: `tools/oracle/style_facts/`. Data: `tests/fidelity/fixtures/style-facts-v1/`.

## What it records

For each CSS property, the oracle records what Chrome 147.0.7727.50 on Linux reports:

- whether it knows the name;
- the computed value of `initial`;
- whether the property is inherited;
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
- **Fixed words:** the CSS-wide keywords and three negative controls.

No list was chosen by hand, and no Div source file was read to build the inputs.

The pack is 42 W3C pages. They're listed in `candidates.json` and `chromium-linux.json` with URL, date, licence and sha256:

- 41 pages are under the W3C Software and Document License. For SVG 2's text chapter, that's as stated on the SVG 2 cover page.
- CSS 2.2's tables chapter is under the W3C Document License, as stated on the CSS 2.2 cover page.

The derived keyword lists come from those specifications.

## Author

The author of this tool has read Div files that are being reimplemented independently. That doesn't affect the output: the
inputs are mechanical, and the output is Chrome's. A fresh reviewer who hasn't read those files reviews the tool.

## Run

Two runs were made with the committed tool at `c9a4398`, each in its own namespace from
`unshare --user --map-current-user --net`:

- **Identity:** the current user. Chrome refuses to run as root with its sandbox on.
- **Loopback:** left down.
- **Chrome:** headless with `--remote-debugging-pipe`, a fresh profile, background networking, component updates and sync
  turned off, and its sandbox on.

| Check | Run 1 | Run 2 |
| --- | --- | --- |
| Network devices | `lo` only, down | `lo` only, down |
| Connect to 192.0.2.1:80 | `ENETUNREACH` | `ENETUNREACH` |
| Chrome exit | 0 | 0 |
| Recorded problems | none | none |
| `results.json` sha256 | `138a1a9d…83a6` | `138a1a9d…83a6` |

| Hash | sha256 |
| --- | --- |
| Chrome binary | `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848` |
| `report.json` | `e3036f6abe7404c43b6485fed95d22f74754f703d7701931162b0c9ba3e202f1` |
| `chromium-linux.json` | `1c9dcff4df6b4bbc4f98a756d9a7066a4abcf6629e9019ff943667db968e6a9d` |
| `candidates.json` | `b40bcbd257f8cdf10a399df339e6a906ee7780fd20d2e092c1383563df7f0f7c` |

Chrome's stderr holds D-Bus connection errors and one GPU command-buffer error, the same kinds seen in earlier captures on this
machine. The capture doesn't show whether Chrome's sandbox was active. It shows only that no `--no-sandbox` flag was passed and
that Chrome started as a non-root user.

## Results

| Count | Value |
| --- | ---: |
| Properties recorded | 567 |
| Enumerated by `getComputedStyle` | 456 |
| `CSS.supports(prop, "initial")` true | 522 |
| Named by the spec pack but unknown to Chrome | 45 |
| Keyword and fixed-word facts | 6,454, of which 4,056 accepted |
| Inherited: `true` / `false` / undetermined | 81 / 251 / 235 |

## Limits

- Linux Chrome only, at scale 1. Computed and specified values only.
- Where values match, computed values can't tell `inherit` from `unset` or `revert`.
- Platform-dependent initial values, such as fonts and system colours, are Linux values.
- Keywords that a specification defines only in prose aren't candidates. Named colours and `<absolute-size>` are examples.
- Inheritance stays undetermined when no accepted keyword or sample separates the parent from an `initial` sibling. One example:
  border widths compute to 0 while `border-style` is `none`.

## Reproduce

```sh
python3 tools/oracle/style_facts/capture.py run --chrome <chrome-linux64/chrome> --spec-pack <pack> --out <empty dir>
python3 -m unittest tools.oracle.style_facts.test_style_facts
```

The pack's `SOURCES` sha256 is `1d2452c46cad8dbd96e8d3b22cb6a5c2128acbcf069f3eef9e9e8ec13028fb9e`. Each page is checked
against its own hash.
