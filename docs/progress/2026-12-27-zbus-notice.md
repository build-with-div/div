# 27 December 2026: RUSTSEC-2026-0724 in zbus

**Notice.** RUSTSEC-2026-0724 (26 December 2026): `zbus` before 6.9.0 stops
reading from a connection when the header of a message has a field with an
unknown code; before 6.0 an unknown flag does the same. The required check
`dependency-security` failed for `Cargo.lock` and `site/showcase/Cargo.lock`,
the two lockfiles that hold `zbus`.

**Change.** `vendor/zbus-v5` is `zbus` 5.13.0 with the correction of 6.9.0 (MIT),
applied through `[patch.crates-io]` in the workspace and the showcase, and
recorded as a dependency backport like `zbus_xml`.

- Unknown fields are skipped without decoding their value, as 6.9.0 does. Ignoring
  them only after decoding would leave a way in: a handle whose file descriptor
  does not exist is a decoding error.
- Unknown flags are left out. `zbus` 6 keeps the bits; the flag type of `zbus` 5
  cannot hold them.
- 6.9.0's `Body::validate` part is not needed: 5.13.0 has no such function.
- Code 0 and a field that runs past the header still end the connection, as in
  6.9.0.

**Why 5.13.0 stays the base.** `zbus` 5.14 and later require Rust 1.87; Div's
floor is 1.85.

**What the check shows.** cargo-audit 0.22.2 compares only packages from
crates.io, so it passes for any vendored `zbus`, corrected or not. The test
`zbus_unknown_header` of `div-platform` shows the correction, and `hardening.yml`
runs it. The check, its rules and its exemptions are unchanged.

**Unmaintained notices.** RUSTSEC-2026-0370 (`zvariant`), 0371 (`zbus_names`)
and 0372 (`zvariant_derive`) are known and exempt until 25 January 2027. Checked
again today: `accesskit_unix` 0.24.2 and `atspi` 0.30.0, the newest, still
require `zbus` 5. After that date the check fails again unless it is reviewed.

**Apps.** An app that takes Div from GitHub resolved to the crates.io copy of
`zbus` 5.13.0, also with the patch table that `div new` wrote until now. `div new`
copies the workspace's patches, so new projects get the new line without a change
to the CLI. For older ones, see `docs/v02/dependency-review.md`.

**Verified.**

- Linux, `cargo test -p div-platform --test zbus_unknown_header`: 3 passed. With
  the crates.io source of 5.13.0 in its place, 2 of the 3 fail: `invalid value:
  10` for the field, `invalid value: integer 248` for the flags. The third
  checks that invalid fields stay errors.
- Linux, with the features `linux,dialog`: `--lib dialog` 5 passed, `--lib
  preferences::linux` 7 passed, `dialog_portal` 5 parts passed on a private bus
  (`dbus-run-session`). `divui`'s `accessibility_screen_reader`: 5 passed, 1
  ignored; it reads AccessKit's tree and needs no bus.
- `check_dependency_security.py` with cargo-audit 0.22.2 and the advisory
  database of 27 December 2026 (a2b2d223): passed for all three lockfiles, no
  vulnerability, three exempt notices.
- `python -m unittest tools.release.test_dependency_security
  tools.release.test_v02_packaging`: 24 passed.
- Windows: `div-cli`'s template tests, 6 passed; `cargo check -p div-platform`.
  `zbus` is not built there.
- An app outside the workspace: with today's patch table its new lockfile has
  the crates.io `zbus` 5.13.0 and cargo-audit names the notice; with the added
  line the same lockfile changes to the vendored one and the notice is gone.

**Not run:** AccessKit against a live accessibility bus, because the Linux test
system has no X server; Rust 1.85 on the changed crate.

**Named gaps.**

- A message of an unknown type still ends the connection, in 6.9.0 too. The
  notice does not name it.
- Decoding a `Header` directly through serde ignores an unknown field only if its
  value can be decoded. Received messages do not take that way.
