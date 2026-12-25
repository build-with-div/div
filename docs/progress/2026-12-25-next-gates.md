# CI gates on `next`, 25 December 2026

What changed, so that the branch `next` passes the cheap CI gates before one pull request to `main`:

- **Class R files take added lines only.** `property-schema.csv` keeps main's rows for `caption-side` and `border-spacing`; the new `crates/div-style/property-inherited-overrides.csv` corrects their `inherited` column (CSS 2.2, sections 17.4.1 and 17.6.1). `generate_properties.py` rejects an override for an unknown property, a duplicate, a value other than true or false, a missing source and a row that changes nothing; `tools.style.test_generate_properties` has a negative case for each. The file goes away when the schema file is replaced as a whole. `canonical-style-fields.csv` keeps main's `OutlineStyle` row; `outline_auto` is a companion field in the generator. In `div-style/src/lib.rs` the gated parser declarations stay and ungated twins compile them; `focus_navigation.rs` keeps `hits_scrollbar` private and adds `hits_scrollbar_at`. Generated output is unchanged (`generate_properties.py --check`: drift 0).
- **Compile fixes** (Windows, Linux, the divui features and Rust 1.85): `WindowIcon` exists without a platform feature, the FFI and tests name new fields, `is_multiple_of` (Rust 1.87) became `%`, broken doc links, unused imports and `mut`, `#[component]` functions allow their tag-style names.
- **Formatting**: rustfmt 1.94.1 on 35 files that `next` left unformatted; the unused `components-gallery/build.rs` copy is gone.
- **Contracts**: `dependency-policy.json` regenerated for the new lockfile. `.gitattributes` marks the recorded WPT expectation TSVs (an empty last field ends in a tab) and the vendored tw-animate-css stylesheet as `-whitespace`.

**Verify**: `python tools/style/generate_properties.py --check`, `python tools/licensing/check_provenance.py --base origin/main`, `python tools/release/generate_v02_contract.py --check`, `git diff --check origin/main...HEAD`.

- **Restored**: `tools/qualification/native_collapsed_tables/pinned-source-receipt.json` and its provenance baseline lines, byte for byte from main; its removal was not approved.
- **Expanded-v36 tool**: `tools/qualification/revise_expanded_manifest.py` writes the policy-only successor of expanded-v35 (audit v5 from the contract generator, the same 201 additions, a record of every pending candidate) and moves the v35 and audit v4 references. Its dry run at `next`'s current tip: pending 35 to 41 (six `inline-size` cases from 27d259bb), non-visual 157 to 151, exact 201. It runs once `next` is frozen.

**Verify**: `python tools/style/generate_properties.py --check` and `python -m unittest tools.style.test_generate_properties`, `python tools/licensing/check_provenance.py --base origin/main`, `python tools/release/generate_v02_contract.py --check`, `git diff --check origin/main...HEAD`. Windows, through the build kit: `check --all-targets` of every workspace package but pixel-compare; the CI desktop feature set; divui with `async,http,testing`; div-platform alone; divui with Rust 1.85.

**Still open** (named gaps):
- `generate_renderer_contract.py --check` fails until expanded-v36 is made (`expanded manifest candidate audit hash changed`).
- `check_provenance.py`: five WPT canvas citations in the generated `tests/wpt-script/tests/canvas/` need a ledger row from the licence guard.
- Follow-up (hardening, after the census pair): a complete four-profile matrix run of v36, then `requalify_expanded_manifest.py` for a measured v37.
- Pre-existing warnings in files unchanged since main are left. Not run here: the test suites, pixel-compare, and the WPT script and dialog coverage checks, whose WPT data is not on this machine.
