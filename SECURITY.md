# Security

Div is an alpha. Fixes go to `main` and into the next version; older versions
get none.

## Reporting a problem

Please do not put the details of a vulnerability in a public issue.

GitHub's private vulnerability reports are not switched on for this repository
yet. Until they are, open an
[issue](https://github.com/build-with-div/div/issues/new) that says only that
you have a security problem to report and, if you like, which crate it is in.
Leave out how it works. A maintainer will arrange a private way to send the
rest.

Useful details for that private report:

- the version or commit (`div --version` prints both), the operating system and
  the Cargo features;
- a small program or file that shows the problem;
- what an attacker could do with it.

There is no promised response time and no reward.

## What counts

- Memory unsafety, or undefined behavior reachable from safe Rust code or from
  correct use of the C ABI.
- Data that an app may load from others, such as images, fonts, SVG files,
  style sheets or HTTP responses, that crashes the app, runs code, or reads
  files or addresses the app did not name.
- `div new`, `div build` or the CI workflows running or shipping something
  that they should not.

Div runs no JavaScript and is not a sandbox: an app and everything it links has
the rights of the user who starts it. A crash that needs code of the app itself
is an ordinary issue.

## Dependencies

CI checks `Cargo.lock` against the RustSec advisories and fails on any that has
no reviewed, dated exemption. See [CI](docs/CI.md).

Cargo does not hand Div's corrected copies of dependencies on to an app. The app
names them in its own `[patch.crates-io]` table, which `div new` writes. For
`zbus` on Linux, see
[the note for apps](docs/v02/dependency-review.md#zbus-backport-rustsec-2026-0724).
