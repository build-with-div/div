# Message bus packages, 30 December 2026

RUSTSEC-2026-0741 of 29 December 2026 concerns `zvariant` before 5.15.2: a
message of 1 MiB can make a program reserve 1 GiB of memory, and some
conversions of received values panic. Div reads messages of other programs on
Linux for dialogs, notifications, the tray, the system's preferences and input
methods.

| Package | Before | Now |
|---|---|---|
| `zbus`, `zbus_macros` | 5.13.0, corrected copy in `vendor/zbus-v5` | 5.19.2 from crates.io |
| `zbus_xml` | 5.1.0, corrected copy in `vendor/zbus_xml-v5_1` | 5.2.1 from crates.io |
| `zbus_names` | 4.3.1 | 4.3.5 |
| `zvariant` | 5.9.0 | 5.15.2 |
| `zvariant_derive`, `zvariant_utils` | 5.9.0, 3.3.0 | 5.15.1, 4.2.1 |
| `zcheapstr` | none | 1.4.0, MIT |
| `quick-xml`, `winnow` 0.7 | 0.41.0, 0.7.15 | none |

- The new versions contain both corrections of our copies
  (RUSTSEC-2026-0724 and the update of `quick-xml`), so the copies are gone.
- They need Rust 1.87, so Div does too. `msrv` in
  `docs/v02/generated/dependency-policy.json` now comes from the manifest.
- `zvariant` 5.15.2 has the same licence file and the same remark about GLib in
  `value.rs` as 5.9.0, so its entry in `licensing/package-texts.toml` only
  names the new version.

## Verification

- `cargo check --locked -p divui --features linux` with Rust 1.87.0 on Linux.
- `cargo test --locked -p div-platform --features linux --test zbus_unknown_header`:
  3 passed. The library tests of dialogs, preferences, notifications and the
  tray: 48 passed.
- `python -m unittest tools.release.test_v02_packaging tools.release.test_package_demos tools.release.test_dependency_security`:
  91 passed.
- `python tools/licensing/check_dependency_licences.py`: no error.

## Left

`cargo-audit` runs in the workflow `dependency-security`; it is not installed
where this was tested.
