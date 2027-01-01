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

Both machines compile the CLI with the same command as a user.
The local registry takes the place of crates.io in this rehearsal.

```sh
cargo install --locked --version =0.1.0-alpha.1 div-cli
div --version
```

The CLI needs Rust and a linker. Compiling it does not build Skia.
The producer uses the installed CLI to create a minimal app. The binding
requests its own binary key, misses a local file and compiles from source.
The packer checks compiler options, longest header path, linked libraries
and notices. The immutable registry checksum identifies the binding package.
The revision alone is insufficient. A registry dependency and a Git
dependency must never share a native lock.

The consumer installs the CLI from the registry on a fresh runner. It downloads from a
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

No lock is produced for a partial set. The reports must identify the
installed CLI version and the binding features for each template.
Review native notices, compiler requirements, the D4 comparison and
the macOS desktop checks before promoting the optional downloads.

## Rehearse the GitHub Release

Use **Skia release** (`.github/workflows/skia-release.yml`) with the numeric
ID of a completed five-host registry run and **dry-run**. Pass the run ID in `RUN_ID`.

```sh
gh workflow run skia-release.yml --ref main -f run="$RUN_ID" -f operation=dry-run
```

Download the `skia-review` artifact. Compare the producer commit and tag in
`source.json`, the five archives, individual checksum files, `SHA256SUMS`,
the CLI lock and the website manifest. Run `sha256sum -c receipt.sha256`
from the artifact root. Compare `sha256sum receipt.sha256` with the job
summary. The receipt identifies these exact files, including the producer.
A rebuild can produce different bytes. Review again if anything changes.

### Stop for release approval

Before the first upload, configure the GitHub environment `skia-release`
with a required reviewer and deployments restricted to main. After approval,
select **publish** on main with the same successful main producer run ID
and approved receipt hash. The workflow verifies the original artifacts,
refuses to reuse an existing tag and creates a separate GitHub prerelease
with just the five archives and six checksum files. Inspect a failed upload
for a draft or a reserved tag before retrying. Never replace published bytes.
The independent tag is `skia-<binding version>-<build number>`. Increase
the number in `tools/release/registry_downloads.py` when a new native set is
needed. Div releases with unchanged native inputs may reuse the tested set.

Once the files are public, the native lock belongs in
`crates/div-cli/skia-archives.lock` and the matching `downloads.json` in
`site/src/data/`. Keep the checkout's root lock intact. Check both files
against the reviewed outputs before packaging. The site links straight to
the same versioned GitHub assets. Verify their public URLs and digests,
then test the packaged
CLI with its embedded lock and no `DIV_SKIA_LOCK` override before publishing.
If no compatible archive exists, the CLI prepares a source build.
Explicitly requesting `skia = "source"` in `[package.metadata.div]`
should select the same build profile.

The CLI ships as Rust source on crates.io. No CLI executable archive,
signing certificate or notarization step is part of this alpha.
The separate CLI candidate workflow is for internal testing only.

## GitHub Actions dry run

Use the **crates.io** workflow (`.github/workflows/crates-io.yml`) on
`main` with its default **dry-run** operation. The same preparation
runs on pull requests that change the workflow or its release script.
It has read-only repository access and no registry secret. It stages a
clean export, resolves and checks the dependencies, then runs
`cargo publish --workspace --registry crates-io --locked --dry-run`
with compilation enabled. Inspect the summary and the `registry-review`
artifact. It contains the lock, all 16 source archives and a receipt
binding their digests to the exact checkout commit. Review a new dry run
after any change. A pull request receipt does not identify the final
commit on main. An index lookup does not reserve a name.

## Publication checkpoint

Confirm crates.io account access, email verification, package ownership and
availability of every name, then obtain approval to publish. Recheck each
normalized package in the order in `tools/release/verify_crates.py` (`ORDER`).
Wait for the registry index to expose each dependency before the next
publish. Keep the CLI last. Run the same app checks with an empty Cargo home,
the public registry and the actual download addresses. Verify the guide on
every host before announcing availability.

For the first alpha, use a GitHub environment named `crates-io` restricted
to main with a required reviewer. Put a short-lived token authorized for
new crate publication in that environment as `CARGO_REGISTRY_TOKEN` only
when ready. Do not copy a developer's local credentials into the checkout.
[Trusted Publishing](https://crates.io/docs/trusted-publishing) is available
after the initial releases. Configure it on each crate before replacing
the first-release authentication for later versions.

Only an authorized manual run on main with the **publish** operation
and the approved SHA-256 of `receipt.json` can reach the environment.
That run first repeats the full dry run and requires an identical receipt.
A fresh job checks the embedded Skia lock, site manifest and public
archive bytes before any registry write. It repeats the package dry run
one crate at a time and compares each archive to the approved checksum.
The upload step skips recompilation to keep build scripts away from the
token. It checks each published index checksum before proceeding.

The [first-publication limit](https://crates.io/docs/rate-limits) permits
an initial burst of five new crates, then one per ten minutes. The job
allows 610 seconds between additional names. Budget at least two hours
plus preparation and reviews. If the job stops, inspect the error and
check the registry before resuming with the same approved inputs.
A matching, non-yanked version is skipped. A different checksum, an
unexpected owner history or a missing index update stops publication.
Crate uploads are permanent and the sequence is not atomic.

An existing app must currently run `div skia --init` to set the native build
profile. Bare Cargo without that profile can leave HarfBuzz unresolved.
Do not advertise a plain Cargo install as a tested renderer setup.
