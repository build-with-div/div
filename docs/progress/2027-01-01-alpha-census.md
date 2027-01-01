# Alpha comparison procedure, 1 January 2027

The **Alpha Chrome comparison** workflow runs the unmodified comparison
runner on Linux x64. A workflow dispatch measures its commit. A pull
request changing the procedure measures its base. Both compare with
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

## Sources

Original automation using the repository's pinned Chrome for Testing
download and existing fidelity and comparison tools. No renderer changes.
