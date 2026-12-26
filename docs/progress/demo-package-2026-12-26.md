# A package of the demo programs, 26 December 2026

- `tools/release/package_demos.py` packs eight built demos into a zip (Windows) or tar.gz (Linux) with a README, `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.txt`, unpacks an archive again and checks it.
- `tools/release/demo_notices.py` makes the notices from Cargo's locked graph, the static libraries in Skia's build and the Rust toolchain. A package without a licence text stops the packing.
- `tools/release/source_notices.py` finds copyright lines in the packages' source files. One that is in none of the package's texts is a problem. `licensing/package-texts.toml` lists the packages whose comments are added to the notices, among them `wuff` and `brotli-decompressor`, whose files name Google.
- An approved entry is still checked: it must bring a text for the licence, and a file under a copyleft licence is always named.
- `.github/workflows/demo-package.yml` does both on GitHub, by hand, as artifacts of the run. It has not run yet, and nothing has been published.
- The eight demos open no console window in a Windows release build with the feature `windows`.
- Verify: `python -m unittest tools.release.test_package_demos`; `python tools/release/package_demos.py texts --system windows --skia-source cargo` (and `linux`).

Open:

- `licensing/package-texts.toml` lists the packages whose text waits for a decision. Until then only a test package can be made.
- Tailwind CSS 4.3.5 (M0002): the repository has no copy of its licence text, and the components' base style sheet follows its preflight.
- `wayland-protocols-plasma` 0.3.12 (Linux, through winit) declares MIT and carries the text of a copyleft licence for some of its protocol descriptions. winit uses one of its protocols, blur; the tried Linux programs hold its names. Which licence that description has was not looked at.
- `wayland-protocols-misc` 0.3.12 (Linux, through smithay-clipboard) declares MIT; its file `protocols/server-decoration.xml` places itself under a copyleft licence. The tried Linux programs do not hold the names of that protocol.
- `cursor-icon` and `winit` have names and descriptions from W3C specifications, under the W3C's licence, which `LICENSING.md` does not list.
- Copyright lines in `crates/div-svg/src/arc.rs` (Google, 2015) and `crates/div-style/src/transform_composition.rs` (The Chromium Authors, 2013 to 2023) are not in `NOTICE`. The packing stops for them.
- Not looked at: the source files of Skia and of the libraries in it.
- The Windows programs need Microsoft's Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`), which a new Windows does not have. The README says where to get it.
- The programs are not signed.
