# Native CLI candidates, 31 December 2026

Release tooling and framework. The checkout builds of `div-cli` keep using
their Git revision. Cargo packages build independently of the checkout.
The release executable requests exact versions of `divui` and, for shadcn,
`div-components`. Cargo creates the app's lock on first resolution. A local
`--framework-path` supplies its own patches and lock.

## Reproduce

Run `python tools/release/package_cli.py --target aarch64-unknown-linux-gnu`
on a clean Linux ARM64 checkout or use the CLI candidates workflow for all
five native targets. Each job verifies the crate with Cargo, builds from
that archive, checks the executable header, includes the notices for the
locked dependency tree and Rust, then unpacks and runs the program without
Cargo on PATH. The output under `out/cli-candidates` includes a checksum
and records the Rust revision, source commit, crate and executable digests.
Use an empty output directory for another run. Candidates are unsigned.

## Local checks

- Windows, `python -m unittest tools.release.test_package_cli` passed three
  tests, covering the workflow list and architecture rejection. With
  `tools.release.test_skia_archives`, `tools.release.test_demo_arch` and
  `tools.framework.test_check_install_flow` the run passed 29 tests.
- Linux ARM64 in WSL, `cargo test --locked -p div-cli` passed 118 tests.
  `cargo clippy --locked -p div-cli --all-targets -- -D warnings` passed.
  The candidate command above produced a Linux ARM64 archive and
  `sha256sum --check` passed.
- Separate experiment using a temporary local registry, all three generated
  manifests resolved with no Git dependencies. The staged manifests used
  published rust-skia 0.97.2 in place of the checkout's Git pin. Each built
  with `cargo build --locked --offline` and staged native sources.
  `DIV_RENDER_PNG=first.png` rendered the minimal, default and shadcn apps
  at 640 by 400, 720 by 480 and 720 by 600. This experiment does not qualify
  the engine or measure the D4 comparison suites.
- An isolated registry build asked Git for the revision when the generated
  config forced a binary download. With that setting removed, the binding
  build script reported that it installed the local archive from the
  registry cache. Git checkout configurations keep their original setting.
  A second offline build of the same minimal app with the local native
  archive produced a byte-identical PNG (`cmp`, Linux ARM64).
- A clean Linux ARM64 CI runner lacked an optional dependency when the
  notice audit ran offline. The packager now runs `cargo fetch --locked`
  inside the extracted CLI workspace before the offline build and audit.

## Adding Div to an existing app

An unpacked Linux ARM64 app with the staged registry dependencies and
no generated Cargo settings failed at link time with unresolved HarfBuzz
symbols, including `hb_shape`. The CLI now offers `div skia --init` for
an existing Div app. It creates a missing Cargo configuration with the
same profile as a new app and refuses to overwrite either Cargo filename.

In the same experiment, `div skia --init` followed by
`cargo build --locked --offline` and `DIV_RENDER_PNG` matched the minimal
template's PNG byte for byte. The second initialization refused the
existing file and left it unchanged. The downloaded Linux ARM64 candidate
from [the first successful run](https://github.com/build-with-div/div/actions/runs/52934052148)
also packaged the app with `div build --locked --debug` given the generated
configuration. The native archive and the registry were local test inputs.
Plain Cargo without this configuration still needs a linkage solution.

## Still required before release

The root `skia-archives.lock` serves Git builds. The CLI's own
`skia-archives.lock` starts empty. Populate it with `skia_bindings` set
to the exact qualified registry version, the native revision and five
matching archives on Div infrastructure. Each entry uses the same features,
option digest, URL, size and checksum as the Git format and specifies the
minimum glibc, MSVC or macOS version. Registry entries are matched only to
the crates.io source. Keep Git archives and registry archives distinct.

The packages are unpublished. Test the real registry graph, licenses, fresh
and locked resolutions, native archives, signing, the Mac desktop and the
user-facing download paths before making these commands public.
