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
embedded FreeType. The separate Vulkan header inventory still needs review.

## Hosted work and remaining gates

The [first archive run](https://github.com/build-with-div/div/actions/runs/52983316969)
at `ea4f2016` built Windows and Linux archives on both architectures. The
archive reader checked all four payloads. The first Mac producer timed out
waiting for a hosted runner. Installation results, the full comparison,
Mac desktop verification and final public distribution remain separate gates.
No crate, tag or website was published by this work.

## Sources

Original release tooling, tests and packaging changes. The registry rehearsal
uses the published Rust packages for the existing Skia dependency. It includes
license notices only, with no code ports or new runtime libraries.
