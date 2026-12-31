# Smaller development builds, 31 December 2026

## What changes

The workspace's `[profile.dev]` now keeps line tables. The test profile
inherits that setting. Backtraces can identify files and source lines.
Full type and variable information takes more space and is still available
with `CARGO_PROFILE_DEV_DEBUG=2` for a development build or
`CARGO_PROFILE_TEST_DEBUG=2` for tests. Changing a profile can leave
both sets of artifacts in a previously used target directory.

In the default, minimal and shadcn `div new` manifests this is a
dependency-only setting under `[profile.dev.package."*"]`. The app keeps
full development symbols. For deep dependency debugging, change the
`debug` entry in that section to `2`. Existing app manifests stay as
they were. Release settings, debug assertions, incremental builds and
Skia's optimization level are unchanged.

## Measurements

Clean Cargo targets on Windows ARM64, Rust 1.101.0, using the same local
Skia archive. Each row includes the previous build for that target. GB
are decimal. The Windows file standard information query supplied allocated
bytes for each file and the measurement counted each hardlinked file
only once. These are target directories, excluding the shared compiler,
registry, source and Skia archive. A checkout using local paths can retain
more incremental work than a published dependency build.

| Target | Full symbols, GB | Line tables, GB | Saved |
| --- | ---: | ---: | ---: |
| Gallery development build | 6.72 | 2.46 | 63.3% |
| Gallery and focused workspace tests | 13.66 | 5.54 | 59.5% |
| Generated default app | 5.80 | 2.94 | 49.3% |
| Same app and tests | 10.21 | 4.54 | 55.5% |

The measurements used `4234f72c38` with and without this change
(local commit `bdaa4c0672` before rebasing). To reproduce the measured
source tree, apply the diff of `3ea6b32362` to `4234f72c38`. Both
built with three Cargo jobs. The workspace used incremental compilation and passed
876 focused tests with 1 ignored. The generated apps used
`div new` with the local framework checkout. Both app builds passed four
tests twice, first recording snapshots and then checking them. All app
sources, snapshots, Cargo locks and first-frame PNGs matched. Neither
app test build recompiled Skia. The first-frame SHA-256 was
`af4788d21bbae6004e5df647f57c4ee01175164142462194d6ce98d508c04fe5`.

The Windows ARM64 runs used the same local Skia archive, overriding the
test app's source-build directive on both sides. After each measurement
Cargo's JSON artifact messages confirmed the selected debug information
for the workspace, the new app and its dependencies. The app itself
retained full symbols. These disk measurements apply to development and
test artifacts. They give no release size or runtime speed estimate.

A separate Rust backtrace probe with line tables and debug assertions
reported the correct source file and caller line at both optimization
levels used here for the app and its ordinary dependencies (0 and 2).

### One-off builds

On the same revision with line tables, repeating the measurements
with `CARGO_INCREMENTAL=0` in fresh target directories gave these
results. This is an optional choice for a single build or a disposable
checkout. Normal builds still keep the incremental cache to speed up
subsequent edits. The additional saving is relative to the line-table
build. The total uses the original full-symbol build as its baseline.

| Target | Normal build, GB | Without incremental, GB | Additional saving | Total saving vs full symbols |
| --- | ---: | ---: | ---: | ---: |
| Gallery | 2.46 | 1.12 | 54.5% | 83.3% |
| Gallery and tests | 5.54 | 2.87 | 48.1% | 79.0% |
| Generated app | 2.94 | 1.34 | 54.3% | 76.8% |
| Generated app and tests | 4.54 | 1.83 | 59.8% | 82.1% |

The same 876 focused tests passed with 1 ignored.
The generated app matched the same sources, lockfile, snapshots and
first frame. Its four tests passed twice.

## Verification on this branch

For each measurement use a new target directory. Keep the same target
for the build and its tests. To check the Cargo profiles afterwards,
repeat the build with `--message-format=json` and check
`profile.debuginfo` and `profile.opt_level` on the compiler artifacts.

```text
cargo build --locked -p components-gallery -p div-compositor --features div-compositor/vulkan
cargo test --locked --no-fail-fast -p div-paint -p div-compositor -p div-engine --features div-compositor/vulkan --lib --test partial_raster --test partial_raster_curves --test backdrop_tiles --test paint_damage --test layered_paint_diagnostics --test source_layer_raster
cargo test --locked --release --no-fail-fast -p div-cli
cargo clippy --locked --release -p div-cli --tests
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

For the default app, build the CLI and use
`div new demo --template default --framework-path <checkout> --path <directory>`.
In that directory run `cargo build --locked` and set `DIV_RENDER_PNG` to a
fresh file when running the app. Run `cargo test --locked` with
`DIV_UPDATE_SNAPSHOTS=1` and again with the variable unset.

The original pair passed 114 and 115 CLI tests with none ignored.
After the CLI distribution work landed, I applied the same patch to
`74f9f14674`. On `3ea6b32362`, 122 CLI tests passed with none ignored,
including the profile regression test for all three templates. Clippy,
the release source check, repository-only audit, notices, formatting
and diff checks passed.

With the ARM64 MSVC 14.52 developer environment active, I generated
minimal, default and shadcn apps with the merged public Skia lock.
All three selected the verified archive from the local cache, kept
the debug setting scoped to dependencies, preserved the Skia profiles
and passed `cargo metadata --locked --offline --no-deps --format-version 1`.
The disk figures above are from the original clean builds.
