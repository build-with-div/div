# Registry rehearsal, 31 December 2026

Release work for [RFC 0027](../alpha/rfcs/0027-registry-distribution.md).
The engine and framework in this checkout continue to use the existing
Git pin. The registry export uses published rust-skia 0.97.2 and excludes
all seven workspace patches. The packaged CLI already requests registry
dependencies. The new checks make it exercise the prebuilt route.

## Local work

On Windows ARM64, `cargo fmt -p div-text -p div-cli -- --check`,
`git diff --check` and `python tools/licensing/generate_notices.py --check`
passed. The following test groups passed 25 and 15 tests respectively.

```sh
python -m unittest tools.release.test_verify_crates tools.release.test_registry_native tools.release.test_skia_archives tools.release.test_package_cli
python -m unittest tools.release.test_dependency_security
```

On Linux ARM64 in WSL, at `a75f6c30`, the staged Cargo 1.101.0
`cargo package --locked` run verified all 16 archives, including the
two public libraries and the CLI. The stage included the extra unpublished
pixel-compare harness for measurement. The largest archive was div-text at
2,302,266 bytes. The project license policy accepted the declarations of
340 external Rust packages. A later change updated notices in the CLI.

The native ARM64 build used Clang 19, the Linux ARM64 CI options and the
published binding. Its 861 Skia compiler commands passed the option check.
The longest included header path measured 83 characters. The native
license files matched the checkout copies after line-ending normalization,
except for the two libpng copyright years. The registry notice carries 2026.
The rust-skia MIT text comes from the project's earlier verified ARM64
archive. The native library check refuses unreviewed libraries, including
embedded FreeType.

A compiler probe against the registry Skia headers printed
`VK_HEADER_VERSION 347`. The allocator revision and both directory licenses
match M0026 and M0027. The header notices changed. The license guard's
notice-only pass at the last change to the Vulkan folder (M0028) classified
23 headers as Apache-2.0, including the platform and video notices.
It refused the oversized core header without reading its contents. M0028
includes the directory license and the new Khronos years. The registry
archive and app checks compare the actual text with the generated notice.
All four first-run archives fail this new check and must be rebuilt.

At `05a28b98`, Cargo on Windows ran `cargo publish --dry-run --locked
--workspace --no-verify` in the resolved export. All 16 packages passed
the static archive checks and Cargo aborted every upload. An additional
Rust 1.87 check caught the direct workspace build of the staged CLI trying
to read the checkout lock. The export now marks its root with the source
commit so the CLI selects its own lock even before packaging.

## Rendering comparison

On Linux ARM64, two builds of `a75f6c30` produced identical PNG bytes for
all 28,224 pairs. The inputs were the 5,932 expanded cases and 1,124
coverage cases (1,053 grid and 71 dialog) at each of the four contract
profiles. One build used the pinned checkout and its verified native
archive. The other used the release dependency changes, including Skia
0.97.2, with the comparison harness retained and the registry native
archive built locally. Both reported successful native installation.
This isolates the dependency change on one machine. It does not measure
Chrome parity, other platforms or a later commit.

For reproduction, use `python3 tools/fidelity_data.py fetch` and verify
the pin. Build each side with `cargo rustc --offline --locked -p pixel-compare
--features div-compositor/vulkan --release -- -C opt-level=0 -C codegen-units=256`.
To bound compiler memory, the test driver registered seven subsets of WPT
modules per build, covering the entire input set. The engine kept its
release settings. Fontconfig used the system rules with the DejaVu
directory as its only system font directory on both sides.

Under `python3 tools/qualification/census_lock.py run --wait --write-dir
<output> -- <driver>`, iterate the expanded contract profiles and the
sorted union of the expanded and coverage IDs in
`tools/qualification/run_renderer_matrix.py`. Use its per-case text, real
font and range-input settings. Run `pixel_compare render <id> <image>
--raster-config <config> --backend <backend> --viewport <width>x<height>
--scale <scale>` on both sides. Compare each PNG SHA-256. The local
record, one JSON array per line containing profile, ID, config, both PNG
hashes and different pixel count, has SHA-256
`dc3345c04511bbb7fe936604df705e2f3552b63c996781153aff1227ffff2424`.
The driver checked all IDs and binary hashes when resuming after WSL
interruptions.

## Hosted work and remaining gates

The [first archive run](https://github.com/build-with-div/div/actions/runs/52983316969)
at `ea4f2016` built Windows and Linux archives on both architectures. The
archive reader checked all four payloads. The first Mac producer timed out
waiting for a hosted runner. Both Linux consumers passed all three
templates. Windows ARM64 passed minimal before ring needed Clang in the
default app. The revised rehearsal exposes Clang for the two larger
templates on that host. Every template still has to install the archive
in both profiles without invoking Ninja. The complete five-host run,
Mac desktop verification and final public distribution remain separate gates.
The [second run](https://github.com/build-with-div/div/actions/runs/52990215820)
at `e5a319ec` built all five archives. Local inspection verified their
payloads and Vulkan 347 attribution. The ARM64 Linux app check then
mistook an entry for M0027 in the project ledger for a bundled checkout
notice. The verifier now rejects the actual old header attribution and
requires the full new notice. The regression test includes Div's real
NOTICE and compositor ledger.

At this revision the locked Linux ARM64 package build and Windows
ARM64 publication dry run produced identical SHA-256 digests for all
16 archives and identical workspace locks. The isolated component preset
correction and its minimum compiler checks are tracked separately in #260.
No crate, tag or website was published by this work.

In the [third rehearsal](https://github.com/build-with-div/div/actions/runs/52997203764)
at `2ed7f2d4`, all three templates passed on Linux and Windows on x64 and
ARM64. The Mac compiled the minimal app and stopped in the notice check.
The resolved metadata lists Vulkan even on macOS, but the native key ends
in `jpegd-jpege-pdf` and Cargo did not compile ash. The platform dependency
on the Vulkan compositor in `crates/div-platform/Cargo.toml` applies only
on Linux and Windows. The release verifier now checks the exact archive
key, the compiled skia-bindings features and the presence of ash. It
requires the corresponding notices in both the archive and packaged app.
The resolved features still participate in the CLI's archive selection.
The combined verify_crates, test_registry_native and test_skia_archives
suites passed 26 tests on Windows ARM64. The earlier four consumer
results do not qualify this revision.

## Registry export on the merged workspace

The [first queue run](https://github.com/build-with-div/div/actions/runs/53017213631/job/164161277702)
failed before the dependency audit. The exporter expected only a workspace
after removing the patches. Main had added a development profile in #257.
On a rebase onto `8ad8f4fa`, the verify_crates tests reproduced the error.
The exporter now preserves every original profile and checks its parsed
value for equality, in the release and comparison workspaces. It still
rejects unexpected root tables and any table after the patches.

On Windows ARM64, `python -m unittest tools.release.test_verify_crates
tools.release.test_registry_native` passed 13 tests. The export retained
`debug = "line-tables-only"`. Cargo metadata with all features resolved
the same lock as the earlier dry run. All 340 dependency declarations
passed the policy check. A new `cargo publish --dry-run --workspace
--locked --no-verify` aborted all 16 uploads. The validator accepted all
16 resulting archives. This checks metadata and content without compiling.
The template change in #257 also selects line
tables for dependency debug information. Hosted runs on earlier commits
measure their own template revision.

## Source installation of the CLI

The alpha distribution decision in RFC 0027 now uses Cargo for the CLI
and treats the Skia archive as an optional accelerator. In an empty Linux
ARM64 Cargo home, with an offline local registry assembled from the
16 packages at `56effee1`, `cargo install --locked --version =0.1.0-alpha.1 div-cli`
installed `div 0.1.0-alpha.1` without building Skia. All three templates
resolved the exact framework version. With no compatible archive in the
packaged lock they set `FORCE_SKIA_BUILD` in the generated Cargo config.
That check stopped before compiling the apps. The five-host rehearsal now
uses Cargo to install the CLI on producers and consumers and records
its version in the reports. Only the Skia archives go into the site manifest.

## Publication rehearsal

The crates.io workflow compiles the staged workspace in a dry run without
credentials and retains the source archives, resolved lock and a receipt
for review. The separate first-publication job needs a manual main run,
the exact approved receipt and an environment secret. Six local
`python -m unittest tools.release.test_crates_io` tests exercise its
guards, order, pacing and failure behavior with simulated registry
responses. No test sends a registry write.

## Sources

Original release tooling, tests and packaging changes. The registry rehearsal
uses the published Rust packages for the existing Skia dependency. It includes
license notices only, including the updated M0028 attribution. No code
ports or new runtime libraries.
