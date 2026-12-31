# Cargo installation and optional Skia downloads, 31 December 2026

The full site links to `/downloads/` from the home page. It shows the
supported targets and verification instructions. An empty
`site/src/data/downloads.json` leaves all downloads unavailable. The
Pages workflow continues to deploy only the existing cover.

## When publishing an approved version

1. Set the version in `site/src/lib/project.mjs` and check the guide.
   Verify the source installation and optional Skia archives on all five
   native hosts. Set `publishedCli` to that exact version string only after
   verifying the command against the public registry. The status of the
   CLI is independent of the optional archive set.
2. Stage just the five Skia files as assets of the matching `v<version>` release.
   The Pages build reads those assets. Users fetch the files and SHA-256
   sidecars directly from `https://div.build/downloads/<version>/`.
3. Add the reviewed list of five records to `site/src/data/downloads.json`.
   Each record gives the Rust `target` and a `skia` object containing
   the archive's `name`, integer `bytes` and lowercase
   `sha256`. See `site/scripts/downloads.test.mjs`. The native lock embedded
   in the final CLI must use those exact Skia URLs and digests.
4. Build the site and run `node scripts/stage-downloads.mjs <assets>` from
   `site/`. The script checks every archive against the reviewed manifest
   before copying into `dist/downloads/`. CI runs this automatically when
   the manifest has entries. The switch from the cover to the full site is
   a separate release decision. Confirm all public bytes and run the guide
   from a clean machine before announcing availability.

The [native rehearsal](https://github.com/build-with-div/div/actions/runs/52983316969/job/164054890916)
ran the minimal Windows ARM64 app with LLVM off PATH. The default app
then stopped when ring could not find clang. The Windows prerequisites
now distinguish the two cases.

## Checks on Windows ARM64

- `python -m unittest tools.framework.test_check_install_flow` passed 11 tests.
  The development smoke test still installs a specified Git revision. It
  checks the release command's syntax separately.
- From `site/`, `npm test` passed 30 tests, including checks for duplicate,
  missing, malformed and corrupt files. `npm run check-reference` and
  `node scripts/check-guide-examples.mjs` passed, with 42 guide examples.
- `npm run build` built 79 pages and `npm run build:cover` verified nine files
  and seven references. Chrome displayed the pending state at widths of
  375 and 430 CSS pixels without overflow and at 1,150 CSS pixels.
  The archive tests use synthetic payloads. They also reject mixed Skia
  revisions and manifests containing CLI downloads.
  No public download or public registry install has been measured.
