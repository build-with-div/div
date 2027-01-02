# Dependency review

Public runtime dependencies added for Div v0.2 are pinned in
`Cargo.lock` and must be stable releases compatible with Rust
1.87 or newer. `generate_v02_contract.py` rejects prerelease packages and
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
this does not change the framework's Rust 1.87 floor or release compiler.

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
| accesskit | 0.25.0 | MIT OR Apache-2.0 | Canonical cross-platform semantic node, tree-update, and action vocabulary. Stable release from the maintained AccessKit project; its Rust 1.85 MSRV is below Div's. |
| accesskit_winit | 0.34.0 | Apache-2.0 | Maintained AccessKit adapter for winit and the Unix AT-SPI bridge; stable and Rust 1.85 compatible. |
| winit | 0.30.13 | Apache-2.0 | Maintained event-loop and window abstraction; stable with an MSRV below Div's. On Linux only its `x11` feature is on: its `wayland` feature always brings in wayland-protocols-plasma ([record](../progress/2026-12-26-linux-without-plasma.md)). |
| xkbcommon-dl | 0.4.2 | MIT | Loads libxkbcommon at run time. winit's X11 backend already brings it in; Div asks it whether libxkbcommon-x11 is installed before winit starts, because winit panics without that library. MSRV 1.64. |
| glutin | 0.32.3 | Apache-2.0 | Maintained EGL/GLX context and surface abstraction; stable with an MSRV below Div's. |
| glutin-winit | 0.5.0 | MIT | Maintained winit bootstrap integration for choosing native EGL/GLX configurations; stable with an MSRV below Div's. |
| gl | 0.14.0 | Apache-2.0 | Khronos-registry-derived OpenGL function loader used by the texture presenter. |
| softbuffer | 0.4.8 | MIT OR Apache-2.0 | Maintained CPU framebuffer presentation on X11 and Windows; stable with an MSRV below Div's. |
| x11-clipboard | 0.9.3 | MIT | X11 CLIPBOARD/PRIMARY selection implementation over x11rb. |
| x11rb | 0.13.2 | MIT OR Apache-2.0 | X11 protocol bindings in Rust. winit and x11-clipboard already bring it in; Div asks through it where the pointer is during a file drag and who owns the clipboard. |
| objc2, objc2-app-kit, objc2-core-foundation, objc2-core-graphics, objc2-foundation, objc2-io-surface, objc2-quartz-core | 0.6.4, others 0.3.2 | MIT (objc2, objc2-foundation); Zlib OR Apache-2.0 OR MIT | Bindings of the public macOS frameworks, generated from Apple's headers, for the pasteboard, panels, menus, the menu bar's icons, layers, the surfaces a frame is drawn into, and settings. Metal and notifications are reached through `objc2` itself. macOS only. muda and accesskit_macos already bring all but objc2-io-surface in. |
| dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT | Runs a file panel on the main thread's queue. macOS only; objc2-core-foundation already brings it in. |
| block2 | 0.6.2 | MIT | Objective-C blocks for the panels' answers and one notification. macOS only; the one package the macOS runtime adds to the lockfile. |

Transitive package `uuid` 1.26.1 is used by AccessKit tree identifiers and is
covered by the same lockfile, license, MSRV, and advisory checks. Scheduled CI
compiles the public headless and Linux framework surfaces with Rust 1.87; the
SDK workflow repeats that compiler floor for both native SDK architectures.

The isolated fuzz workspace pins `libfuzzer-sys` 0.4.13 under its combined
MIT/Apache-2.0 and NCSA license. It is maintained by the Rust Fuzz project,
requires a nightly compiler only for fuzz execution, and is excluded from the
runtime workspace and all release artifacts.

All eleven crates.io packages declare Apache-2.0, repository/homepage metadata,
the Rust 1.87 floor, and the workspace's version. Internal dependencies carry both a
local path and an exact registry version. The non-publishable `div-ffi`
crate is packaged as the native SDK after the same dependency review.

## The Linux message bus packages

On Linux, Div uses `zbus` itself, for file dialogs, the appearance settings,
opening links and showing a file in its folder, and through AccessKit for
screen readers. It uses `zbus` 5.19.3 and `zvariant` 5.15.2 from crates.io.
These have the repairs of three notices:

- RUSTSEC-2026-0724: one message with an unknown header field or flag cut a
  program off from the bus. The test `zbus_unknown_header` of `div-platform`
  covers it.
- RUSTSEC-2026-0741: a message of 1 MiB could take up 1 GiB of memory, and some
  conversions of received values could end the program.
- RUSTSEC-2026-0752: a service that registers, removes or looks up objects
  while it answers calls could deadlock and answer no more.

They need Rust 1.87. Until 29 December 2026 Div's floor was 1.85, and Div carried
its own corrected copies of `zbus` 5.13.0 and `zbus_xml` 5.1.0. An app did not
get those by itself, because Cargo does not hand a `[patch]` table on. Now an app
gets the repaired packages without one. A project that `div new` made before
still has two lines for `zbus` and `zbus_xml` in its `[patch.crates-io]` table:
remove them when you move it to a newer Div.

`zbus_xml` 5.2 no longer uses `quick-xml`, so the notices about that package
(RUSTSEC-2026-0194 and 0195) don't concern Div any more.

The production lock also selects `crossbeam-epoch` 0.9.20, which fixes
RUSTSEC-2026-0204. Fuzz has a separate lock; both active locks remain subject to
the complete strict security check.
