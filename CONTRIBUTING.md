# Contributing to Div

Div is developed in the Cargo workspace at the repository root. It is before
its first alpha: [the plan](docs/alpha/plan.md) says what alpha.1 contains and
[status](docs/status.md) what works today.
The GN/C++ Blink backend and the SP2 experiments stay in the archived
[Open UI repository](https://github.com/zhuowcui/open-ui); they are not part
of Div.

## Getting started

1. Fork and clone the repository.
2. Install the prerequisites in [the development guide](docs/DEVELOPMENT.md).
3. Create a focused branch from the latest `main`; alpha tracks work in their
   own worktree, as described in [the workspace instructions](AGENTS.md).
4. Build and test the crate you change.

```bash
cargo test --locked -p divui --features async,http,testing
cargo test --locked -p div-engine
```

Name the crates: testing the whole workspace also builds the comparison tools,
which need much more memory. On Linux, set `RUST_MIN_STACK=4194304` as CI does.

Headless builds are the default. Use the `linux` feature when changing the
native X11/Wayland runtime and `windows` for the Win32 one. Tests marked
`linux-oracle` compare with captures from Linux and are ignored on Windows. A
Chromium checkout is not required.

## Code and API rules

- Format the Rust files you change with `rustfmt`, and run Clippy for changed
  packages. CI checks formatting with `tools/ci/check_rust_format.py`, which
  runs on Linux; `cargo fmt --all --check` misses files.
- Keep every public crate and internal dependency on the coordinated v0.2
  version declared by the workspace.
- Treat `div-style` as the only public source of style value definitions.
- Implement what the web platform does, for every page, and not only the case
  at hand. Expected values come from a recorded capture of the pinned Chrome,
  a web-platform test or a section of a specification, never from Div's own
  output. What still differs is named, in the test and in the record.
- Keep window-system dependencies behind Cargo features so headless consumers
  do not acquire Linux display dependencies.
- Document the safety contract for every unsafe block and FFI entry point, and
  add negative tests for malformed inputs.
- Preserve single-thread affinity for mutable engine state. Only immutable
  scene snapshots may cross to the compositor thread.

The generated C header is C11-compatible. Public symbols use the `divui_`
prefix, opaque types use the `Oui` prefix, and exported functions return
`DivUiStatus`. New public structs require `struct_size` and `abi_version`; UTF-8
inputs are length-delimited.

## Licensing

Div contains only original code and code from permissively licensed
sources, with their notices. Read [LICENSING.md](LICENSING.md) before porting
anything or adding a dependency. Record ports and upstream citations in
`licensing/ledger.toml`, regenerate the notices, and fill in the *Sources*
section of the pull request template.

```bash
python3 tools/licensing/generate_notices.py --check
```

## Generated files

Never hand-edit generated style, ABI, migration, or closure artifacts. Change
their schema/source and rerun the corresponding generator. Verification must
be read-only and deterministic.

```bash
python3 tools/style/generate_properties.py --check
python3 tools/ffi/generate_ffi.py --check
python3 tools/release/generate_v02_contract.py --check
python3 tools/wpt/generate_sp20_closure.py --check
```

## Correctness and release gates

Behavior changes need proportionate Rust, C ABI, conformance, and compile-fail
coverage, and a test that fails without the change. Rendering changes must not
make a page of the census or the coverage suites worse; both compare with
pinned Chrome with zero tolerance. The frozen 5,731-image replay is a
diagnostic, not a gate. Do not introduce test-ID branches, reference
substitution, synthetic geometry, hidden fallbacks, network access, or
unclassified exclusions.

At minimum, run the relevant package tests and:

```bash
python3 tools/release/build_v02_linux.py --verify-source
python3 tools/ffi/verify_abi.py
python3 tools/accountability/audit.py
git diff --check
```

See [the CI contract](docs/CI.md) for the hosted matrix, scheduled hardening,
and release proof. Performance and accessibility regressions in required
scenarios are release blockers.

## Pull requests and commits

- Keep `main` as the authoritative experimental implementation. Integrate
  and verify useful experiment changes in your track's checkout; do not leave
  implementation work in side checkouts for the reviewer to merge. See [the
  workspace instructions](AGENTS.md).
- Keep each change logically scoped and include tests for behavior changes.
- Use one PR at a time per track, targeting `main`; do not create PR stacks.
  When its CI is green, add it to the merge queue
  (`python tools/enqueue_pr.py <number>`; `gh pr merge` cannot queue here,
  because this repository does not allow auto-merge), which tests it against
  the latest `main` and the PRs ahead of it and merges it; rebase only on a
  conflict or a failed queue run, and never bypass the queue. See
  [AGENTS.md](AGENTS.md). Record failing checks honestly, including any
  failures explicitly accepted for an experimental integration. Such an
  integration does not waive renderer or release qualification.
- Update API, migration, and unsupported-feature documentation together, and
  add a breaking change to the [changelog](CHANGELOG.md).
- Put a short dated record of the change in its own file under
  `docs/progress/`: what changed, the evidence, how to verify it and what is
  still open.
- Record significant design decisions in `docs/adr/` using the template.
- Use a concise component-oriented subject such as
  `engine: invalidate intrinsic sizes after text mutation`.
- Do not include build outputs or release credentials.

## Reporting problems

Use the issue forms: one for a fault, one for a page that looks or behaves
differently from Chrome, and one for a missing web feature. `div doctor`
prints most of what they ask for. Report a security problem as described in
[SECURITY.md](SECURITY.md), not with its details in an issue.
