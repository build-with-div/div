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

Apart from the choice of specification pages, nothing is chosen by hand. The inputs are:

- **Names:** every longhand that Chrome's `getComputedStyle` enumerates, plus every property named in a propdef table of the
  specification pack.
- **Keyword candidates:** for each property, the identifiers in its `Value` and `New values` grammars. `<type>` and
  `<'property'>` references are expanded through the pack's productions. Function names and quoted literals are dropped.
- **Type samples:** one fixed value per basic data type (`TYPE_SAMPLES`: for example `7px` for `<length>`), used for each property
  whose expanded grammar references that type. They're chosen per type, never per property.
- **Fixed words:** the CSS-wide keywords, and three nonsense tokens. They're negative controls only for properties without
  `<custom-ident>` in their grammar: Chrome accepts `qqnotakeyword` wherever a `<custom-ident>` is allowed, so "accepted"
  can mean "matched `<custom-ident>`".

The pack is a hand-chosen folder of read-only specification pages, with a `SOURCES` file that gives each page's URL, final URL,
date, licence and sha256. The licence field is an identifier, optionally followed by its basis in parentheses. Every page is
checked against its hash. The output names each page that was used, with its URL, final URL, file name, sha256, licence and
licence basis, so that the derived keyword lists can be attributed and the pack rebuilt.

Properties that Chrome enumerates but no pack page defines get no keyword candidates or samples. Only the CSS-wide keywords and
the controls are tried for them, so most of them stay undetermined.

## Facts per property

| Field | Meaning |
| --- | --- |
| `enumerated` | Listed by `getComputedStyle` |
| `sets`, `kind` | The properties that `prop: initial` sets on `element.style`. `kind` is `longhand` (only `prop`), `shorthand` (more than one), `sets_one_other` (one other name: an alias, or a shorthand with one longhand, which this can't tell apart) or `unknown` (none). `all` is a shorthand that `element.style` lists as itself, so it's classed as `shorthand` by name |
| `supports_initial` | `CSS.supports(prop, "initial")` |
| `plain_computed` | Computed value on an unstyled element under the fixed parent |
| `initial_computed`, `initial_specified` | Computed and serialised specified value of `prop: initial` |
| `samples[value]` | The same three facts for each type sample |
| `keywords[word]` | `supports`, `specified` (from `element.style`) and `computed` for each candidate and fixed word |
| `inherited`, `inherited_by` | Under a parent set to each accepted spec keyword in sorted order, then each accepted sample, an unstyled child is compared with a sibling set to `initial`. The first keyword where the parent differs from that sibling decides: `true` if the child matches the parent, `false` if it matches the sibling. Otherwise `"undetermined"`. Shorthands get `"shorthand"`: their longhands can differ, so the longhands carry the label |

Every probe element is the custom element `x-facts`, which has no user-agent style. The fixed parent is `display: block`, `400px` by
`300px`, with `font-size: 16px`.

## Running

Linux only:

```sh
python3 tools/oracle/style_facts/capture.py run --chrome <chrome-linux64/chrome> --spec-pack <pack> --out <empty dir>
python3 tools/oracle/style_facts/capture.py run --chrome <chrome-linux64/chrome> \
  --candidates tests/fidelity/fixtures/style-facts-v1/candidates.json --out <empty dir>
```

The second form reuses the committed candidates, so no spec pack is needed. `run` refuses a Chrome binary whose sha256 isn't
the pinned `CHROME_SHA256`, and each run fails if `Browser.getVersion` doesn't report `147.0.7727.50`.

Each run is a separate process in a new user and network namespace, created with
`unshare --user --map-current-user --net`. It runs as the current user, because Chrome refuses to run as root with its sandbox
on, and loopback stays down. Before Chrome starts, it checks these things and logs them:

- only `lo` exists, and it is down;
- a connect to `192.0.2.1:80` fails with `ENETUNREACH` or `EHOSTUNREACH`.

A network namespace doesn't block the host's Unix sockets that have a filesystem path, since the filesystem is shared. The
runner logs the count in `/proc/net/unix`, which lists only the new namespace's sockets.

Each run also records the font configuration Chrome will see: the number of fonts `fc-list` gives under Chrome's environment,
a sha256 of that sorted list, the fontconfig version, and what `fc-match` picks for `serif`, `sans-serif` and `monospace`.

Chrome runs headless with these settings:

- `--remote-debugging-pipe`, so no TCP port is used;
- a fresh profile with `HOME` inside it;
- background networking, component updates and sync turned off;
- a fixed `--window-size=800,600`;
- no `--no-sandbox` flag. The capture doesn't show whether the sandbox was active.

Chrome's output goes to files in the run folder.

The capture is `COMPLETE` only when:

- both runs exit cleanly with no recorded problem;
- both runs report the same browser version and font configuration;
- both `results.json` files are byte-identical.

It then writes:

- `style-facts-v1.json`: the facts, limits, sources, browser version, font configuration and input hashes;
- `report.json`: the hashes of Chrome, the scripts, the page, the candidates and both results, and where the candidates came
  from: a spec pack (with its `SOURCES` sha256) or a `candidates.json`, with the path only when it is inside the repository.

The tests check that a committed capture's report matches the committed scripts, page, candidates, sources and limits.

## Limits

These are also recorded in the output:

- Linux Chrome only, at device scale 1. Computed and specified values only.
- Where values match, computed values can't tell `inherit` from `unset` or `revert`.
- Platform-dependent values are this machine's Linux values: initial values such as fonts and system colours, and keyword facts
  such as `font: caption`, which computes from the system font.
- The pack is a hand-chosen set of pages. Properties outside it get no candidates or samples.
- Keywords that a specification defines only in prose aren't candidates.
- "Accepted" can mean "matched `<custom-ident>`".
- Inheritance stays undetermined when no accepted keyword or sample separates the parent from an `initial` sibling.
  Shorthands are labelled `shorthand`.
- Byte-identity is shown for two runs on one machine.
