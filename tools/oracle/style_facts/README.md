# style-facts-v1

A black-box oracle that records what the pinned Chrome 147.0.7727.50 says about
CSS properties:

- which names it knows;
- each property's initial value;
- whether the property is inherited;
- which keywords each property accepts.

It reads computed and specified styles only. It never looks at layout or paint.

| File | Purpose |
| --- | --- |
| `spec_candidates.py` | Builds the inputs mechanically from a local specification pack (see below). |
| `probe.js` | Runs in the page. Records what Chrome reports. |
| `capture.py` | Runs Chrome twice in an isolated network namespace and writes the facts and a report. |
| `test_style_facts.py` | Tests for the candidate builder and capture helpers. They need no Chrome. |

## Inputs

Nothing is chosen by hand. The inputs come from three places:

- **Names:** every longhand that Chrome's `getComputedStyle` enumerates, plus every property named in a propdef table of the
  specification pack.
- **Keyword candidates:** for each property, the identifiers in its `Value` and `New values` grammars. `<type>` and
  `<'property'>` references are expanded through the pack's productions. Function names and quoted literals are dropped.
- **Type samples:** one fixed value per basic data type (`TYPE_SAMPLES`: for example `7px` for `<length>`), used for each property
  whose expanded grammar references that type. They're chosen per type, never per property.
- **Fixed words:** the CSS-wide keywords, and three nonsense tokens as negative controls.

The pack is a folder of read-only specification pages, with a `SOURCES` file that gives each page's URL, date, licence and
sha256. Every page is checked against its hash. The output names each page that was used, with its licence, so that the
derived keyword lists can be attributed.

## Facts per property

| Field | Meaning |
| --- | --- |
| `enumerated` | Listed by `getComputedStyle` |
| `supports_initial` | `CSS.supports(prop, "initial")` |
| `plain_computed` | Computed value on an unstyled element under the fixed parent |
| `initial_computed`, `initial_specified` | Computed and serialised specified value of `prop: initial` |
| `samples[value]` | The same three facts for each type sample |
| `keywords[word]` | `supports`, `specified` (from `element.style`) and `computed` for each candidate and fixed word |
| `inherited`, `inherited_by` | Under a parent set to each accepted spec keyword in sorted order, then each accepted sample, an unstyled child is compared with a sibling set to `initial`. The first keyword where the parent differs from that sibling decides: `true` if the child matches the parent, `false` if it matches the sibling. Otherwise `"undetermined"` |

Every probe element is the custom element `x-facts`, which has no user-agent style. The fixed parent is `display: block`, `400px` by
`300px`, with `font-size: 16px`.

## Running

Linux only:

```sh
python3 tools/oracle/style_facts/capture.py run --chrome <chrome-linux64/chrome> --spec-pack <pack> --out <empty dir>
```

Each run is a separate process in a new user and network namespace, created with
`unshare --user --map-current-user --net`. It runs as the current user, because Chrome refuses to run as root with its sandbox
on, and loopback stays down. Before Chrome starts, it checks these things and logs them:

- only `lo` exists, and it is down;
- a connect to `192.0.2.1:80` fails.

Chrome runs headless with these settings:

- `--remote-debugging-pipe`, so no TCP port is used;
- a fresh profile with `HOME` inside it;
- background networking, component updates and sync turned off;
- its sandbox left on.

Chrome's output goes to files in the run folder.

The capture is `COMPLETE` only when:

- both runs exit cleanly with no recorded problem;
- both `results.json` files are byte-identical.

It then writes:

- `style-facts-v1.json`: the facts, limits, sources and input hashes;
- `report.json`: the hashes of Chrome, the scripts, the page, the candidates and both results.

## Limits

These are also recorded in the output:

- Linux Chrome only, at device scale 1.
- Where values match, computed values can't tell `inherit` from `unset` or `revert`.
- Platform-dependent initial values, such as fonts and system colours, are Linux values.
- Keywords that a specification defines only in prose aren't candidates.
- Inheritance stays undetermined when no accepted keyword or sample separates the parent from an `initial` sibling.
