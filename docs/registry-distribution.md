# Rehearsing the alpha distribution

[RFC 0027](alpha/rfcs/0027-registry-distribution.md) defines the five targets.
The developer checkout retains its existing renderer pin and native lock.
The following checks use an exported copy of the committed sources. None of
the commands uploads a crate, creates a release or changes the live website.

## Rust packages

Use Python 3.12 or later, the native toolchain and the same compiler settings
as the platform CI job. Run from a clean checkout.

```sh
python -m unittest tools.release.test_verify_crates tools.release.test_registry_native
python tools/release/verify_crates.py
```

The verifier exports the 16 packages at HEAD, removes the checkout overrides,
pins skia-safe to 0.97.2, copies the project license and notices, and resolves
the new graph once. It checks declared licenses and asks Cargo to package and
verify the entire set with that lock. It checks each compressed archive,
including Cargo's normalized dependency edges, source identities, versions,
lockfile and notices. Use `--archives <folder>` for static inspection only.
The CI dependency-security job includes the staged lockfile alongside the
three existing locks. It keeps the candidate lock with the audit receipt.

Use `python tools/release/verify_crates.py --stage out/registry-source`
to retain a new source directory. This just exports the files. The exported
lock still needs resolution with `cargo metadata --all-features --format-version 1`
in that directory. Keep the resolved lock and compare it to the reviewed
candidate. A release must use a tested commit and resolution. Running
`cargo publish` from the developer workspace would use the wrong Skia.

The package excludes the large Noto Color Emoji comparison fixture. The
checkout requires that file. Keep distinct Cargo target directories for
the checkout, staging workspace and unpacked crates.

## Native rehearsal

Run the `skia-archives` workflow with its registry input enabled.

```sh
gh workflow run skia-archives.yml --ref <commit-branch> -f registry=true
```

The producer and consumer jobs run on separate native machines. Each prepares
the workspace archives, copies the exact locked third-party dependencies
from Cargo's sparse cache into a temporary local registry, and creates an
empty Cargo home that uses this registry offline. The Cargo mirror assumes
Cargo's sparse cache layout. A missing record or checksum mismatch fails
the run. This exercise cannot establish public crates.io availability.

The producer uses the packaged CLI to create a minimal app. The binding
requests its own binary key, misses a local file and compiles from source.
The packer checks compiler options, longest header path, linked libraries
and notices. The immutable registry checksum identifies the binding package.
The revision alone is insufficient. A registry dependency and a Git
dependency must never share a native lock.

The consumer uses the packaged CLI on a fresh runner. It downloads from a
loopback server and checks the debug and release installations against the
archive. All three templates must draw nonblank, byte-identical first frames
in both profiles. Native fallback compilation fails this check.
On Windows ARM64 the minimal template runs with LLVM off PATH. The other
two receive Clang for the networking dependency ring. Ninja stays disabled
and the installed Skia files must still match the archive. The archive
and the packaged app must both carry the Vulkan 347 notices when enabled.
The native archive key and compiler artifacts for skia-bindings and ash
must agree. Cargo metadata alone can report Vulkan on macOS even though
the compiled app and archive omit it. Each frame report includes the
features from the binding's compiler artifact.

Download the artifacts and generate a **candidate** lock for review.

```sh
gh run download <run> --pattern 'registry-skia-*' --dir out/archives
gh run download <run> --pattern 'registry-results-*' --dir out/reports
python tools/release/registry_downloads.py --artifacts out/archives --reports out/reports --out out/lock-review
```

No lock is produced for a partial set. Review native notices and compiler
requirements, the D4 comparison, the macOS desktop checks and signing
arrangements before promoting any bytes. The CLI lock belongs in
`crates/div-cli/skia-archives.lock`. Keep the checkout's root lock intact.
Run the CLI candidates workflow at the commit containing the reviewed lock.
Verify the final CLI downloads, including any signing and notarization. The
build record must identify the final binary.

```sh
python tools/release/registry_downloads.py --artifacts out/archives --reports out/reports --cli out/final-cli --out out/site-review
```

The resulting `downloads.json` is for the website's reviewed manifest. Keep
the five CLI archives and five matching Skia archives together. Install from
the public Div URLs and verify the hashes and native routes after deployment.

## Publication checkpoint

Confirm crates.io account access, email verification, package ownership and
availability of every name, then obtain approval to publish. Recheck each
normalized package in the order in `tools/release/verify_crates.py` (`ORDER`).
Wait for the registry index to expose each dependency before the next
publish. Keep the CLI last. Run the same app checks with an empty Cargo home,
the public registry and the actual download addresses. Verify the guide on
every host before announcing availability.

An existing app must currently run `div skia --init` to set the native build
profile. Bare Cargo without that profile can leave HarfBuzz unresolved.
Do not advertise a plain Cargo install as a tested renderer setup.
