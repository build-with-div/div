# Registry Skia assets on GitHub Releases, 1 January 2027

[The release procedure](../registry-distribution.md#rehearse-the-github-release)
uses the existing five-host producers and consumers. A manual workflow
validates the source run, prepares the matching site and CLI records and
binds the tag, commit and all eleven release files to a receipt. Only the
explicit publish operation on main with that receipt can reach the
`skia-release` environment. Use a protected environment with a reviewer.
Never attach a CLI executable. Keep the developer checkout lock independent.

The site links directly to the pinned assets and their individual checksum
files. It no longer downloads or deploys binary files. The CLI already
follows HTTPS redirects and checks the expected bytes. The crates.io job
checks both records against the same release and reads the public bytes
before uploading anything.

## Verification

- `python -m unittest tools.release.test_crates_io tools.release.test_verify_crates tools.release.test_registry_native tools.release.test_skia_archives` passed 34 tests.
- `node --test site/scripts/downloads.test.mjs` passed both tests.
- `python tools/release/registry_downloads.py` with the [previous five-host run](https://github.com/build-with-div/div/actions/runs/53098672504) at 069880e7, the runbook paths and `--commit` set to its full SHA generated five matching site and CLI addresses. All 14 files passed `sha256sum -c receipt.sha256`. This historical branch run is for dry runs only.
- `python tools/release/build_v02_linux.py --verify-source`, `python tools/accountability/audit.py --repository-only` after fetching the pinned data and `python tools/licensing/generate_notices.py --check` passed. Hosted CI builds and checks the ABI.

The checked-in registry lock and manifest remain empty. No upload, public
download check or launch took place. Deployment requires a new run from
main and review of the exact files.

## Sources

Original workflow, tooling, tests and documentation. No new dependencies or ports.
