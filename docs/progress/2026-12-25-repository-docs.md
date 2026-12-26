# Repository docs say what is there (25 December 2026)

- `docs/status.md` is rewritten: what works, the last published measurements and the known limits. Numbers of the final measurement are marked as waiting.
- `docs/alpha/plan.md`: sections 1 to 5 of the alpha.1 definition have a state and the merge, test or record behind it. Section 5 names the main scenario of each of the seven samples.
- `CHANGELOG.md`: breaking changes since the import, found by comparing the public items of `divui`, `div-components` and `div-platform` and the C header at `d98e9747` with today, then the additions.
- `README.md`, `CONTRIBUTING.md`, `crates/div-components/README.md`, `docs/v02/unsupported-features.md`, `docs/v02/packaging.md`, the status lines of RFC 0002 and RFC 0003, and one entry in each track file that links the records of 24 to 26 December.
- New: `SECURITY.md` and three issue forms.
- `crates/div-components/tests/readme.rs` compiles and runs the example in the components README and fails when the two differ.
- Verify: `cargo test -p div-components --test readme`; `python3 tools/site/test_support_matrix.py`; the totals in `docs/status.md` are the sums of `site/src/data/support.json` and of `tests/fidelity/components/evidence/reference-v1.json`; each test that the plan names is a file in a crate's `tests` folder.
- Open: private vulnerability reports are switched off on GitHub, so `SECURITY.md` asks for an issue without details. `docs/DEVELOPMENT.md`, `docs/CI.md` and the other pages in `docs/v02` still speak of v0.2 and were not checked. The comparison of public items reads the source with a script, so it can miss changes in macros and in re-exported crates.
- No product code changed. Needs census: no.

## Sources

Original work.
