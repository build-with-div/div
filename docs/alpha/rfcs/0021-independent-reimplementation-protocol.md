# RFC 0021: Independent reimplementation protocol

Status: Draft. Owner: the licensing programme (orchestrator), with the
licensing policy in `LICENSING.md`. Consumers: every track.

## Problem

Div contains only original code and code from permissively licensed sources,
with notices. Some files' provenance can't currently be shown to be compatible
with that rule. Those files are being reimplemented independently. That work
needs one protocol, so that each replacement can be checked and none of them
regresses rendering. This RFC changes no API or behavior.

## Proposal

1. **Roles.** An *implementer* has not seen the file being replaced, at any
   revision. They work in an export of `main` made by
   `tools/isolation/export_tree.py`, which omits the withheld files, `docs/`,
   agent instruction files and git history. A *reviewer* works under the same
   limits. A *gatekeeper* runs builds, tests and the census with full access,
   and returns to the implementer only pass or fail and test names.
2. **Inputs.** An implementer may use:
   - specifications from W3C and WHATWG, fetched with the URL, date and
     licence recorded;
   - black-box measurements of the pinned Chromium 147.0.7727.50, such as
     `style-facts-v1`;
   - the interface manifest from `tools/isolation/interface_manifest.py`;
   - filtered compiler results and test outcomes from
     `tools/isolation/build_broker.py`;
   - sources on the allowlist in `LICENSING.md`, with their notices and
     ledger entries.
3. **Not used:** the withheld files at any revision, descriptions of them,
   browser engine source of any kind unless a slice's brief allows a specific
   allowlisted file, and sources outside the allowlist.
4. **Gaps.** A behavior that no specification or measurement settles is
   recorded as a named fidelity gap.
5. **Restarts.** If an implementer sees a withheld file, that attempt is
   discarded and logged. A new implementer starts again from a fresh export.
6. **Each replacement PR:**
   - removes the old file with `git rm`;
   - keeps the public Rust API and the C ABI, or names an approved change;
   - passes `generate_properties.py --check` and
     `generate_renderer_contract.py --check`;
   - runs a full census and coverage pair (D4) with identical results, or
     names a gap approved before merge;
   - carries the sections *Sources used*, *Not read*, *Possible indirect
     influence* and *Verification*, and states that it makes no claim about
     licensing.
7. **Indirect influence**, disclosed where it applies:
   - names kept for compatibility (types, variants, fields, setters and C
     constants);
   - existing tests and their expected values;
   - comments in code that uses the replaced file;
   - identifiers in filtered compiler results;
   - design documents written against the earlier structure;
   - for AI implementers, the possibility that training data included public
     browser source.

## Affected tracks

- **Engine**, which owns most of the files: while a file's replacement is
  open, changes to it are limited to single-line additions, and new logic goes
  in new files. The style schema and computed style are frozen briefly during
  that slice's final rebase.
- **Framework and components:** no API or C ABI change is expected.
- **Fidelity:** census pairs queue through `census_lock.py` like any other
  run.
- **Contributors who have read a file being replaced** don't write its
  replacement. They request changes through the programme lead.

## Migration

1. This protocol and the ledger.
2. The specification pack and the `style-facts-v1` oracle.
3. Small independent files.
4. Style enums, then computed style and the schema, with their regenerated
   output.
5. Remaining groups.

Each replacement is one PR that lands with its tests, generator checks and
census pair, so `main` stays green between them.
