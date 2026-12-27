# A package of the demo programs, 26 December 2026

- `tools/release/package_demos.py` packs eight built demos into a zip (Windows) or tar.gz (Linux) with a README, `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.txt`, unpacks an archive again and checks it.
- `tools/release/demo_notices.py` makes the notices from Cargo's locked graph, the static libraries in Skia's build and the Rust toolchain. A package without a licence text stops the packing.
- `tools/release/source_notices.py` finds copyright lines in the packages' source files. One that is in none of the package's texts is a problem. `licensing/package-texts.toml` lists the packages whose comments are added to the notices, among them `wuff` and `brotli-decompressor`, whose files name Google.
- An approved entry is still checked: it must bring a text for the licence. A file that names a copyleft licence as its own in the usual words is listed in the notices, also without a copyright line (until now such a source file was passed over).
- `texts` and `pack` also read the rows of `licensing/dependencies.toml` that wait for a decision; the first version did not. They stop for the American English hyphenation patterns in div-text and for libjpeg-turbo and libpng in Skia. They list FreeType (two rows) and 26 npm packages of the site and reference-app build, which are not in the programs, and don't stop for them. The fields `ships` and `skia_library` of a row say which it is; a row without `ships` counts as shipping.
- Before the build, `texts` reports of ICU only its entry: its licence file comes with Skia's build, which `pack` needs anyway. The first version of the workflow would have stopped there on every run.
- `.github/workflows/demo-package.yml` does both on GitHub, by hand, as artifacts of the run. It has not run yet, and nothing has been published.
- The eight demos open no console window in a Windows release build with the feature `windows`.
- Verify: `python -m unittest tools.release.test_package_demos`; `python tools/release/package_demos.py texts --system windows --skia-source cargo` (and `linux`).

Open:

- `licensing/package-texts.toml` lists the packages whose text waits for a decision, and `licensing/dependencies.toml` has three open rows about something in the programs. Until all are decided only a test package can be made.
- ICU's row in `licensing/dependencies.toml` has no status, though its note calls the choice of its text open. The packing stops for ICU because of its entry in `licensing/package-texts.toml`.
- Nothing checks `ships = false` for an npm package, nor for a file inside a package (`[[licence_file]]`, also when Cargo's graph links the package) or a `[[bundled]]` row that is not about a library in Skia.
- Tailwind CSS 4.3.5 (M0002): its licence text is packed; its entry still waits for the decision.
- Comments that name an origin without a copyright line are not found by the tool. Four packages with such comments have an entry, all pending: `skrifa` (FreeType, HarfBuzz), `fastrand` (an answer on Stack Overflow), `libc` (Linux kernel) and `zvariant` (GLib).
- Closed: `wayland-protocols-plasma` and `wayland-protocols-misc` waited for a decision here. Div no longer depends on them or on any other Wayland package (`2026-12-26-linux-without-plasma.md`), so their entries are gone.
- `cursor-icon` and `winit` have names and descriptions from W3C specifications, under the W3C's licence, which `LICENSING.md` does not list.
- Closed: the copyright lines in `crates/div-svg/src/arc.rs` and `crates/div-style/src/transform_composition.rs` that the packing stopped for. `texts` and `pack` no longer report them.
- Not looked at: the source files of Skia and of the libraries in it.
- The Windows programs need Microsoft's Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`), which a new Windows does not have. The README says where to get it.
- The programs are not signed.
