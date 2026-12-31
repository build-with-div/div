# Licensing

Div is licensed under the [Apache License, Version 2.0](LICENSE). It contains
only original code and code from permissively licensed sources, with their
notices. This page states the rule every change follows, and how the
repository records and checks it.

## The rule

1. **Every line is our own work or comes from an allowed source.** Code from
   an allowed source keeps its upstream copyright and licence notice and has
   an entry in the [ledger](licensing/ledger.toml).
2. **Allowed licences** (SPDX identifiers): `MIT`, `MIT-0`, `BSD-2-Clause`,
   `BSD-3-Clause`, `Apache-2.0`, `ISC`, `Zlib`, `BSL-1.0`, `0BSD`, `CC0-1.0`,
   `Unicode-3.0` and `Unicode-DFS-2016`.
3. **Specifications** (WHATWG under CC-BY-4.0, W3C documents under the W3C
   licences) may be used to implement behaviour. Text copied from a
   specification, such as a style sheet or a table of values, gets a ledger
   entry with its attribution.
4. **Never use code under any other licence.** Code under the GPL, LGPL,
   AGPL, MPL, EPL, CDDL or SSPL families, source-available code and code
   whose licence is unknown is not read, copied, translated, paraphrased
   line by line, ported or added as a dependency. An exception needs an
   explicit, recorded ruling from the maintainers before any work starts.
5. **Ports from an allowed source** record the exact upstream path and
   revision in the ledger and keep the upstream notice, which the generated
   notice files reproduce. The pull request discloses the port.
6. **Dependencies** (Rust, npm and Python, including their transitive
   dependencies) must be under allowed licences. A new dependency, or a new
   library replacing existing code, comes with evidence that quality does
   not regress: exact pixel results, the existing tests, and the public API
   and C ABI unless a change to them is approved. Writing our own code or
   forking a permissive library are both fine.
7. **Fonts and data files** under other licences (for example the SIL Open
   Font License) are bundled only as unmodified data, listed in the ledger
   as reviewed exceptions. They are never a source of code.
8. **Disclosure.** Every pull request has a *Sources* section that says what
   it used: original work, specifications, ported sources with their ledger
   ids, or new dependencies.

## Getting upstream files

Upstream source is fetched only with
[`tools/licensing/fetch_upstream.py`](tools/licensing/fetch_upstream.py). It
downloads one file at a time at a pinned revision, classifies its licence
in memory, and saves only allowlisted files, read-only, under
`out/chromium-ref/` (Chromium `147.0.7727.50`, or web-platform-tests inside
Chromium at `09d377d9`) or `out/fluent-ref/` (GitHub: `fluentui-blazor-v5.2.0`
and `fluentui-system-icons-acc9fdaa`, both MIT), with a line in
`SOURCES-fetch-upstream.txt`. A refused file is never written to disk and its
content is never printed. Do not fetch or open upstream source any other way,
and do not search clones of upstream repositories.

```bash
python tools/licensing/fetch_upstream.py third_party/blink/renderer/core/layout/block_node.h
python tools/licensing/fetch_upstream.py --classify-only <path>   # record the class only
python tools/licensing/fetch_upstream.py --revision fluentui-blazor-v5.2.0 --classify-only <path>
```

## The ledger and the notices

[`licensing/ledger.toml`](licensing/ledger.toml) has one entry per upstream
file Div ports or cites:

- `id` (permanent, `L0001`...), `upstream`, `path`, `revision` and `spdx`;
- `notice`, a text under [`licensing/notices/`](licensing/notices/), required
  for a port;
- `licence_evidence`, how the licence was established;
- `ported_to`, the Div files whose code was ported from it, and
  `referenced_by`, the files that only cite it;
- `retired_in`, set once the Div files have been replaced with Div's own
  code: the commit that replaced them.

Records are never deleted. A retired record keeps the rest of its text: its
files are history and need not exist any more, and Div code may not cite it
again, because a new use needs a new record. The generated notices list it under
*Earlier versions*, with its licence notice, for the versions that contained
the files. Dropping such a notice is the owner's decision.

`[[material]]` entries record bundled third-party material: npm builds,
fonts and data. `[[fact]]` entries (`F0001`...) record facts Div relies on and
their basis: the names and values of a public interface, a program's recorded
configuration, or results captured by running it. Facts have no notice. The root [`NOTICE`](NOTICE) and each crate's
`THIRD_PARTY.md` are generated from the ledger; never edit them by hand.

```bash
python tools/licensing/generate_notices.py          # after a ledger change
python tools/licensing/generate_notices.py --check  # what CI runs
```

To record a port: fetch the source with the tool, add a `[[source]]` entry
with the next free id, add its notice under `licensing/notices/` when the
file has its own header (`fetch_upstream.py --notice-to` saves only the
notice), regenerate the notices and name the ledger id in the pull request's
*Sources* section.

## Pull request *Sources* section

Use the template's section. Examples:

```markdown
## Sources

- Original work.
```

```markdown
## Sources

- Specification: CSS Box Alignment Level 3, section 5.3.
- Ported: L0042 (`third_party/blink/renderer/core/layout/block_node.h` at 147.0.7727.50).
- New dependency: `foo` 1.2.3 (MIT), with the census and coverage pair in the description.
```

## Files being reimplemented

Some files' provenance is being re-established by independent
reimplementation. They are listed in `licensing/provenance-baseline.toml`,
each in one of two classes:

- **R, replace only:** the file may be deleted, replaced as a whole (the
  old citations gone and every new one in the ledger), or extended by
  additions only (no line removed or changed and no new upstream
  citation).
- **P, pending:** ordinary edits are allowed, but the file's violations may
  not grow.

The list may only shrink. An addition needs the approval recorded in the
pull request that makes it, and the *Sources* section must name the file.
`licensing/provenance-baseline.txt` lists the same files and classes in a
plain form for other tools.

## Checks

CI runs these in the `python-accountability` and `dependency-security` jobs:

- `tools/licensing/check_provenance.py` finds upstream file citations and
  port-style wording ("ported from", "extracted from", "mirrors") under
  `crates/`, `tools/`, `tests/` and `include/`. Each must match a ledger
  source that lists the file (in `ported_to` for port-style wording).
  Baseline files may keep the violations listed for them and no more, and
  class R files change only as described above. It also fails on any
  tracked file whose header or SPDX line grants a copyleft licence.
- `tools/licensing/check_dependency_licences.py` checks every package in the
  Cargo and npm lockfiles that Div builds or runs in CI, and every tool a
  workflow installs, against the allowlist. Anything else needs a reviewed
  entry in `licensing/dependencies.toml` naming its exact version and
  declared licence; fonts and data are listed there too. It also fails for a
  package on disk that holds a file named after a licence of the GPL family
  (it reads names only), unless such an entry names that file. An entry with
  the status `pending_user_decision` is held at that version and not accepted:
  the check prints it on every run, so a run without errors can still have
  open decisions.
- `tools/licensing/check_pr_sources.py` requires the *Sources* section and
  that it names every ledger entry and baseline file the pull request adds.
- `tools/licensing/generate_notices.py --check` keeps `NOTICE` and the
  `THIRD_PARTY.md` files in step with the ledger.

Run them locally with `python tools/licensing/<tool>.py`. When a baseline
file loses violations, `check_provenance.py --shrink-baseline` lowers its
counts; the dependency check takes `--offline` when the crates are already
downloaded.
