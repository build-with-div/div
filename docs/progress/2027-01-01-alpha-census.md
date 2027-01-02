# Alpha comparison procedure, 1 January 2027

The **Alpha Chrome comparison** workflow runs the unmodified comparison
runner on Linux x64. Run it manually to measure the selected commit.
A pull request from this repository changing the comparison procedure
measures its base commit so the diagnostic code cannot change the
renderer under test. The comparison uses
ca2dacb8 from the [29 December record](2026-12-29-comparison.md).
Each pair uses the same pinned browser and shares only an identity-checked
oracle cache and Cargo target. All builds clean the local renderer packages.

To stay within compiler memory, seven independent hosted machines use
the same WPT module groups as the [registry comparison](2026-12-31-registry-qualification.md).
Each runs under the census lock. Only generated test registrations are
filtered in disposable detached worktrees. The source differences, build
receipts, report exit codes, per-frame records and mismatched images
are kept. The operator must check that every profile has the complete
manifest exactly once before using any totals.

These are diagnostic comparisons. The partial drivers cannot certify a
clean, unpartitioned renderer or a perfect match. The existing exact
qualification command and its gate remain unchanged.

## Check the measurement

The report job generates a `checked-counts` artifact. For a local check,
download the seven job artifacts into separate subdirectories, with Python
and the same Pillow version as the workflow. Give the tool the full commit
of the measured code. Pass the UTC date of the measurements.

```sh
gh run download "$RUN" --pattern 'comparison-*' --dir out/measurements
python tools/site/paired_support.py --artifacts out/measurements --candidate "$COMMIT" --date "$DATE" --output out/checked
```

The checker requires every expected case exactly once in each profile on
each side, verifies the build receipts and rejects different browser pixels
or rendering configurations. It uses the original site generator for per-area
and per-property counts. It reports any page further from Chrome even when
the total number of exact frames has risen. Review `comparison.json` and the
original reports and any outstanding ownership errors before accepting the counts. Never copy frames from a
focused investigation into these runs.

Run `python -m unittest tools.site.test_paired_support tools.site.test_support_matrix`
to check the counting and failure cases.

## Sources

Original automation using the repository's pinned Chrome for Testing
download and existing fidelity and comparison tools. No renderer changes.
