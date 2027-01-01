# RFC 0027 — Registry packages and native downloads for alpha.1

## Problem

An app outside the checkout inherits neither the workspace patches nor its
native compiler settings. Five packages request an unpublished Skia version.
The CLI embeds files above its package root and emits Git dependencies. The
text package includes an emoji comparison fixture that takes its compressed
archive above 10 MB. A Git install test cannot verify a registry install.

## Proposal

Ship `divui` (Rust name `div`), its dependency closure, `div-components`
and `div-cli` (command `div`) at a single prerelease version. For example,
a desktop app adds this dependency and imports `div::prelude::*`.

```toml
[dependencies]
divui = { version = "=0.1.0-alpha.1", features = ["desktop"] }
```

Release templates use exact registry versions, including test dependencies.
Keep local development via `--framework-path`. A standalone Cargo consumer
must link without a checkout. Verify published rust-skia against the current
HarfBuzz, Vulkan and rendering requirements before changing the pin.
Keep the comparison fonts byte-identical and available to every existing
comparison suite. Production font selection stays unchanged.

Install the CLI from its published Rust source with
`cargo install --locked --version =0.1.0-alpha.1 div-cli`. The alpha
does not distribute CLI executables. Keep GitHub as a contributor path.

Host optional Skia downloads on Div's GitHub Releases for Windows and Linux
on x64 and ARM64, and macOS on Apple Silicon. Identify native archives by
binding source, version, target, options and features. Verify their digest
and runtime compatibility before use. A supported app using a compatible
archive must build without fetching Div source from GitHub or compiling Skia.
Use a separate, versioned Skia tag for the exact tested archives. Keep the
same URLs in the CLI and the website. Keep source builds available. Test
all five targets before release.

## Affected tracks

Engine verifies linkage, fixtures and D4 comparisons. Framework owns CLI
inputs, registry templates, diagnostics and app builds. Components verifies
the shadcn template. Release owns package verification, native archives,
notices and distribution. Website publishes tested commands and downloads.

## Migration

1. Stage and test the full registry graph before switching the defaults.
   Keep the Git workflow usable during staging. Preserve old download URLs.
2. Install the CLI with Cargo and build the five native archives. Test all three templates
   outside the checkout, including a second machine with an empty cache.
3. Verify the packages and notices, then publish in dependency order. Test
   public downloads and the exact guide commands before announcing alpha.1.
   Existing projects can stay pinned or replace their Git dependencies and
   Div-specific patches, refresh the lock and regenerate native settings.
