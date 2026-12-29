# Dependency review

Public runtime dependencies added for Div v0.2 are pinned in
`Cargo.lock` and must be stable releases compatible with Rust
1.85 or newer. `generate_v02_contract.py` rejects prerelease packages and
freezes the lockfile digest.

## Required security check

`tools/release/check_dependency_security.py` audits both
`Cargo.lock` and `fuzz/Cargo.lock`. The existing
`rust-parity` CI job and release source-contract job run it. Every SDK, Debian
and RPM build also runs it, including local `--allow-dirty` and prebuilt-library
builds. The generated dependency-policy digest check alone does not inspect
advisories, licenses or transitive compiler requirements.

The checker requires cargo-audit **0.22.2**, installed separately with Rust
**1.94.1**. The tool's own [manifest requires Rust 1.88](https://github.com/RustSec/rustsec/blob/281452c35cf0870969042374110f099a411bc185/cargo-audit/Cargo.toml);
this does not change the framework's Rust 1.85 floor or release compiler.

```bash
cargo +1.94.1 install cargo-audit --version =0.22.2 --locked \
  --root /tmp/openui-audit-tool
python3 tools/release/check_dependency_security.py \
  --cargo-audit /tmp/openui-audit-tool/bin/cargo-audit \
  --output /tmp/openui-dependency-security
```

Use a new output directory outside the checkout. The checker uses an isolated
explicit configuration, a freshly fetched official RustSec database, no ignored
advisories or target/severity filters, and `--deny warnings`. It accepts only
the dated, reviewed `unmaintained` notices in its `REVIEWED_EXEMPTIONS` list,
matched by advisory and crate. Expired or unused exemptions fail; see
[the zbus review](https://github.com/zhuowcui/open-ui/blob/29104c1575a21d9818ea60db238cf16ff125f03e/docs/progress/dependency-audit-zbus-exemption-2026-10-25.md). It also fetches
the official sparse registry entry for every locked crates.io version and
checks its checksum and yank status. This separate completeness check is
required because cargo-audit can omit yank checks after an index-fetch error.
Network errors, malformed or partial results, findings, changed source bytes or
changed lockfile bytes/mtimes all fail. No dependency is updated automatically.

Raw tool output, process status, tool hash, database revision, registry response
bytes and before/after source identities are retained in the output directory.
CI uploads that evidence on failure as well as success. Security evidence is a
current measurement; a passing generated-policy check is not a passing audit.
Standalone vendor lockfiles describe inactive vendor build graphs; dependencies
used by the framework and fuzz workspace are audited through their active
lockfiles. A new standalone release graph requires explicit admission.

## Dependency inventory

| Package | Version | License | Purpose and maintenance review |
|---|---:|---|---|
| accesskit | 0.25.0 | MIT OR Apache-2.0 | Canonical cross-platform semantic node, tree-update, and action vocabulary. Stable release from the maintained AccessKit project; its Rust 1.85 MSRV matches Div. |
| accesskit_winit | 0.34.0 | Apache-2.0 | Maintained AccessKit adapter for winit and the Unix AT-SPI bridge; stable and Rust 1.85 compatible. |
| winit | 0.30.13 | Apache-2.0 | Maintained event-loop and window abstraction; stable with an MSRV below Div's. On Linux only its `x11` feature is on: its `wayland` feature always brings in wayland-protocols-plasma ([record](../progress/2026-12-26-linux-without-plasma.md)). |
| xkbcommon-dl | 0.4.2 | MIT | Loads libxkbcommon at run time. winit's X11 backend already brings it in; Div asks it whether libxkbcommon-x11 is installed before winit starts, because winit panics without that library. MSRV 1.64. |
| glutin | 0.32.3 | Apache-2.0 | Maintained EGL/GLX context and surface abstraction; stable with an MSRV below Div's. |
| glutin-winit | 0.5.0 | MIT | Maintained winit bootstrap integration for choosing native EGL/GLX configurations; stable with an MSRV below Div's. |
| gl | 0.14.0 | Apache-2.0 | Khronos-registry-derived OpenGL function loader used by the texture presenter. |
| softbuffer | 0.4.8 | MIT OR Apache-2.0 | Maintained CPU framebuffer presentation on X11 and Windows; stable with an MSRV below Div's. |
| x11-clipboard | 0.9.3 | MIT | X11 CLIPBOARD/PRIMARY selection implementation over x11rb. |
| x11rb | 0.13.2 | MIT OR Apache-2.0 | X11 protocol bindings in Rust. winit and x11-clipboard already bring it in; Div asks through it where the pointer is during a file drag and who owns the clipboard. |
| objc2, objc2-app-kit, objc2-core-foundation, objc2-core-graphics, objc2-foundation, objc2-quartz-core | 0.6.4, others 0.3.2 | MIT (objc2, objc2-foundation); Zlib OR Apache-2.0 OR MIT | Bindings of the public macOS frameworks, generated from Apple's headers, for the pasteboard, panels, layers and settings. macOS only. muda and accesskit_macos already bring them in. |
| dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT | Runs a file panel on the main thread's queue. macOS only; objc2-core-foundation already brings it in. |
| block2 | 0.6.2 | MIT | Objective-C blocks for the panels' answers and one notification. macOS only; the one package the macOS runtime adds to the lockfile. |

Transitive package `uuid` 1.26.1 is used by AccessKit tree identifiers and is
covered by the same lockfile, license, MSRV, and advisory checks. Scheduled CI
compiles the public headless and Linux framework surfaces with Rust 1.85; the
SDK workflow repeats that compiler floor for both native SDK architectures.

The isolated fuzz workspace pins `libfuzzer-sys` 0.4.13 under its combined
MIT/Apache-2.0 and NCSA license. It is maintained by the Rust Fuzz project,
requires a nightly compiler only for fuzz execution, and is excluded from the
runtime workspace and all release artifacts.

All eleven crates.io packages declare Apache-2.0, repository/homepage metadata,
the Rust 1.85 floor, and the workspace's version. Internal dependencies carry both a
local path and an exact registry version. The non-publishable `div-ffi`
crate is packaged as the native SDK after the same dependency review.

## XML dependency backport and publication gate

The Linux accessibility graph uses `zbus_xml` 5.1.0 through
`zbus-lockstep` 0.5.2 and AccessKit. Its upstream `quick-xml` 0.38 requirement
selects a version affected by RUSTSEC-2026-0194 and RUSTSEC-2026-0195. The
patched `quick-xml` 0.41 line supports Rust 1.79, while newer published
`zbus_xml` releases require Rust 1.87. Div retains its Rust 1.85 floor.

The workspace therefore applies `vendor/zbus_xml-v5_1`: the official MIT
licensed 5.1.0 crate with only its normalized `Cargo.toml` dependency
requirement changed from `quick-xml` 0.38 to 0.41. Its Rust source, tests,
license and original manifest remain byte-identical to the upstream archive.
`OPENUI-BACKPORT.json` records the official archive checksum, each original
and retained file checksum, the manifest change, and the canonical retained
source inventory digest. The upstream standalone lockfile is omitted because
the active production graph is governed by the framework lockfile.

The production lock also selects `crossbeam-epoch` 0.9.20, which fixes
RUSTSEC-2026-0204 and retains its Rust 1.61 minimum. Fuzz has a separate lock;
both active locks remain subject to the complete strict security check.
Dependency resolution and source review do not replace Rust 1.85 compilation,
Linux feature checks, upstream XML round-trip/error guards or a fresh audit.

Cargo only honors `[patch]` at the final consuming workspace root;
[dependency manifests do not propagate patches](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html#the-patch-section).
This local backport does not make the registry copy of `zbus_xml` 5.1.0 patched.
The SDK ships the verified backport source and license, identifies it in the
SBOM, and adds an explicit root patch to its Rust example manifests. Standalone
crates.io consumer publication remains blocked until a compatible fixed
upstream graph is published or an actual consumer explicitly applies and
qualifies the backport. Publishing a Div crate alone cannot satisfy that
gate.

## zbus backport: RUSTSEC-2026-0724

`zbus` before 6.9.0 stops reading from a connection when the header of a
message has a field with an unknown code, and before 6.0 also when it has an
unknown flag. On Linux, Div uses `zbus` 5.13.0 itself, for file dialogs, the
appearance settings, opening links and showing a file in its folder, and through
AccessKit. No published `accesskit_unix` or `atspi` uses `zbus` 6 (crates.io,
27 December 2026), so a newer `zbus` in Div would leave the old one in the
graph.

`vendor/zbus-v5` is the official MIT licensed 5.13.0 crate with the correction
of 6.9.0: a field with an unknown code is skipped without decoding its value,
and an unknown flag is left out. A field with code 0 is still an error, as in
6.9.0. `OPENUI-BACKPORT.json` lists the six files that differ and the checksums
of both official archives. The base stays 5.13.0 because later releases that
AccessKit's newest version asks for (`^5.19`) require Rust 1.87, and Div's floor
is 1.85.

The security check passes because no lockfile of Div holds the crates.io copy
any more. `cargo audit` does not look at vendored crates, so the correction is
shown by the test `zbus_unknown_header` of `div-platform`, not by the check.

**What this means for an app.** On Linux, a program on the same message bus can
send one message that cuts an app with the uncorrected `zbus` off from the bus.
The usual buses pass such a message on: dbus-broker one with an unknown field,
and current versions of dbus-daemon one with an unknown flag. A file dialog that
is open then fails, and until the app is restarted it no longer follows a change
of the dark mode and screen readers can lose it. AccessKit and atspi have no release with the
corrected `zbus` yet, and Cargo does not hand Div's `[patch]` on to an app, so
the app needs the line itself, with the Div commit that its other lines name:

```toml
[patch.crates-io]
zbus = { git = "https://github.com/build-with-div/div", rev = "<commit>" }
```

`div new` writes this line into new projects. An older project gets it by moving
to a newer Div, as [Getting started](https://div.build/docs/getting-started/)
describes; the commit has to be one that has `vendor/zbus-v5`.
