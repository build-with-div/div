# A package of the demo programs, 26 December 2026

- `tools/release/package_demos.py` packs eight built demos into a zip (Windows) or tar.gz (Linux) with a README, `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.txt`, unpacks an archive again and checks it.
- `tools/release/demo_notices.py` makes the notices from Cargo's locked graph, the static libraries in Skia's build and the Rust toolchain. A package without a licence text stops the packing.
- `.github/workflows/demo-package.yml` does both on GitHub, by hand, as artifacts of the run. It has not run yet, and nothing has been published.
- The eight demos open no console window in a Windows release build with the feature `windows`.
- Verify: `python -m unittest tools.release.test_package_demos`; `python tools/release/package_demos.py texts --system windows` (and `linux`).

Open:

- `licensing/package-texts.toml` lists the packages whose text waits for a decision. Until then only a test package can be made.
- Tailwind CSS 4.3.5 (M0002): the repository has no copy of its licence text, and the components' base style sheet follows its preflight.
- `wayland-protocols-plasma` 0.3.12 (Linux, through winit) declares MIT and carries the text of a copyleft licence for some of its protocol descriptions. Which ones the programs use was not looked at.
- The Windows programs need Microsoft's Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`), which a new Windows does not have. The README says where to get it.
- The programs are not signed.
