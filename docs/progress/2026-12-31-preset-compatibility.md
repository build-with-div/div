# The component preset on Rust 1.87

The registry rehearsal at `e5a319ec` failed on Linux ARM64 with Rust
1.87.0 at `crates/div-components/src/preset.rs:26`. Rustc reported E0080
on a constant referring through a slice to a static LazyLock. An isolated
reproduction also failed with Rust 1.88.0 and 1.89.0. Making the value
static compiled with Rust 1.87.0.

The component build script probes that expression with autocfg 1.5.0
(MIT or Apache-2.0, already in the workspace lockfile). The existing constant remains
available on compilers that accept it. Other compilers expose a static
with the same name and type. The preset is Copy. Call sites continue to
pass `div_components::PRESET` by value. Do not put a preset with lazy
sheets in a constant on those older compilers.

The separate website showcase already locks autocfg 1.5.1. The build
requirement accepts the 1.5 series so both lockfiles keep their audited
versions. Each lock gains only the dependency edge for div-components.

## Checks

On this branch at `221b0de4`, Rust 1.87.0 also passed all 273 unit
tests with the checkout's locked Skia archive on Linux ARM64. The first
CI run flagged the generated hash of the workspace lock. Regenerating
with `python tools/release/generate_v02_contract.py` changed that hash
alone. The check with `--check` then reported zero drift. The subsequent
dependency check flagged the missing edge in the separate showcase lock.
With both edges present, `python tools/licensing/check_dependency_licences.py`
on Windows returned zero errors. The 27 existing pending decisions did
not change.

On the working branch, `cargo fmt -p div-components -- --check`,
`git diff --check` and `cargo metadata --locked --all-features --offline
--format-version 1` passed.

In a separate Linux ARM64 export of `e5a319ec` with this patch, Rust
1.87.0 passed the CLI, desktop, networking and component check below.
The unit suite passed 273 tests on Rust 1.87.0 and 1.101.0. The first
compiler used the static, the second selected the constant. The new
test checks both sheet identities and order, and the browser preset.

```sh
cargo check --locked --offline -p div-cli -p div-components -p divui \
  --features divui/desktop,divui/http,divui/websocket
cargo test --locked --offline -p div-components --lib \
  --features divui/desktop -- --test-threads=2
```

The export used the locally built registry Skia archive. The component
unit suite requires the checkout's 21 icon fixtures and their license.
The first test attempt without that directory passed 272 and failed
`icons::tests::every_icon_matches_its_vendored_lucide_file` on file lookup.
Restoring `tests/fidelity/components/assets/icons/lucide` from the same
commit allowed the complete suite to run. No fixture or exactness check
changed. These results do not qualify a published crate or a renderer.
