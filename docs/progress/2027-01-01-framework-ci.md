# Framework CI on 1 January 2027 UTC

The [post-merge run](https://github.com/build-with-div/div/actions/runs/53058532926)
at `97b1d081` failed three checks after the queue had passed. Both fixes
are needed to run the required checks together.

## Linux D-Bus dependency

The [security job](https://github.com/build-with-div/div/actions/runs/53058532926/job/164329012633)
found [RUSTSEC-2026-0752](https://rustsec.org/advisories/RUSTSEC-2026-0752.html)
in the workspace, showcase and staged registry lockfiles. The platform
crate pinned zbus 5.19.2, including its peer-to-peer tests. Pin zbus
and zbus_macros to 5.19.3. Both registry packages declare MIT and Rust
1.87. Only their versions and checksums change in the two tracked locks.
Regenerate the dependency policy digest. No new exemption.

Local checks on Windows ARM64 passed with `cargo metadata --locked
--all-features --format-version 1`, `cargo metadata --locked --manifest-path
site/showcase/Cargo.toml --format-version 1`, `python tools/release/generate_v02_contract.py
--check` and `python tools/licensing/check_dependency_licences.py`. The
license check reported zero errors and the same 27 pending decisions.
The security job audits the resulting dependency graph, including the
exported registry workspace.

## Empty years in date controls

The [Linux](https://github.com/build-with-div/div/actions/runs/53058532926/job/164329012376)
and [Windows](https://github.com/build-with-div/div/actions/runs/53058532926/job/164329012611)
tests reported 11 differences in 2,655 comparisons in
`crates/divui/tests/date_fields_oracle.rs`. The pinned Chromium records
store the year 2026. The engine initializes an empty year from UTC in
`crates/div-engine/src/date_fields.rs`. The recorded first arrow press
on the empty year and the two subsequent increments or decrements
therefore became stale in 2027.

The comparison now checks the capture year and each recorded year value
before using the corresponding year relative to the test clock. Only
seven specific states use the clock. The field parts, complete values,
events, changed part and focus are still compared exactly. The fixtures,
gap list and production code are unchanged.

On Linux ARM64, a standalone `cargo test --offline --lib` run of the
new helper and the year-boundary test passed against both fixture files.
It checks unchanged 2026 results, exactly 11 changes for 2027 and both
neighboring years. The full runtime check is
`cargo test --locked -p divui --features desktop,testing --test date_fields_oracle`
with the native dependencies in CI.
