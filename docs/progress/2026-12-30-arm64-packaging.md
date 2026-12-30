# Native Windows and Linux ARM64 packages, 30 December 2026

The [first ARM64 runs](2026-12-29-arm.md) exercised the framework and the
demo packer with synthetic programs. These measurements use native builds
from `setup/arm64`, starting at `621f6a1f`. The four targets are MSVC on
Windows and glibc on Linux, each on x64 and ARM64.

## What changed

- **Build tools.** `.github/actions/windows-skia/action.yml` selects the
  installed ARM64 MSVC toolset on Windows 11. Windows x64 keeps 14.44.35207.
  `tools/ci/msvc_toolset.py` requires the native linker and the selected
  STL. The first ARM64 build also found that toolset's ATL and MFC headers.
  Only those headers from the same toolset are allowed beside its STL.
- **Skia.** `tools/release/skia_archives.py flags` provides the native Rust
  host's options for the demos and workspace. ARM64 omits SSE3. The packer
  checks the actual compiler commands and compares all three templates
  with desktop examples. The earlier headless comparison omitted Vulkan.
  The lock checks every target's revision, files and options. Its checked-in
  entries have no download hashes, so new projects still build from source.
- **Cargo.** The first Linux archive consumers rendered their pictures,
  then found zero build logs. `tools/skia_prebuilt.py` now pairs the Skia
  folder with either `build/skia-bindings-*/output` or
  `build/skia-bindings/*/run/stdout`. The archive check still rejects a
  source build, multiple runs and any changed file. The demo packer finds
  the library names in both layouts too.
- **Demos.** The first Linux packages stopped at three unlisted libraries.
  `tools/release/package_demos.py` now reports the Ubuntu packages for
  `libXinerama.so.1`, `libXt.so` and `libvulkan.so.1` as optional. The
  unversioned Xt symlink comes from `libxt-dev`. The default install
  command and the CLI's Debian package list keep their existing runtime
  requirements. An unknown library still stops packaging.
- **Install.** `tools/framework/check_install_flow.py` checks the output
  folder and PE or ELF machine before it moves and runs the app. This also
  catches an x64 program that Windows on ARM could start under emulation.
  The ARM workflow checks the generated configuration against the lock,
  including the absence of SSE3, independently of the CLI's wording.

## Verification

These are manual workflow runs on the branch. Each command takes the
chosen ref. The workflows upload artifacts and do not publish releases.

- `gh workflow run demo-package.yml --ref setup/arm64` at `d3d79169`
  [passed all four jobs](https://github.com/build-with-div/div/actions/runs/52734559370).
  Each packed all eleven programs with notices and checked and rendered
  the unpacked programs. The two ARM64 downloads also passed
  `python tools/release/package_demos.py check <archive> --unpack <fresh-dir> --render`
  on Windows 11 ARM64 and Ubuntu 24.04 ARM64 under WSL. All 22 frames were
  nonblank and each pair had the same dimensions. No cross-OS pixel
  equality is assumed.
  On Linux ARM64, `readelf -d` showed none of the three additional names
  in any executable's `NEEDED` entries. A second startup check put empty
  files with those three names first in each demo's `LD_LIBRARY_PATH`.
  All eleven windows gained focus under Xvfb with Openbox, had none of
  the three libraries mapped and exited successfully on Alt+F4. This
  check covers startup and closing, not every optional feature.
- `gh workflow run skia-archives.yml --ref setup/arm64` at `d3d79169`
  [built all four archives and passed all four consumer jobs](https://github.com/build-with-div/div/actions/runs/52736069913).
  Each clean app used its own host's archive without Skia compiler tools
  and rendered identical development and release frames.
  `python tools/release/skia_archives.py lock <artifacts> --number 1 --lock <temporary-file>`
  accepted their manifests, hashes and notices. On Ubuntu ARM64 under WSL,
  `python3 tools/release/skia_archives.py try <artifacts> --div <div> --work <fresh-dir> --release`
  installed the Linux ARM64 archive from [the previous build](https://github.com/build-with-div/div/actions/runs/52730992940)
  with a local development CLI. Its hash matches the second build.
  The default app drew byte-identical 720 by 480 PNGs with 370 colors in
  dev and release. This local check had build tools installed.
- `gh workflow run install-flow.yml --ref setup/arm64` at `9a2dba68`
  [passed all eight jobs](https://github.com/build-with-div/div/actions/runs/52736277623).
  Both the default and explicit source settings used source on all four hosts.

The first [PR check](https://github.com/build-with-div/div/actions/runs/52739681475)
caught a change to the table of required Debian packages. The CLI compares
that table with the template and the shipping guide. After separating the
optional names, `cargo test --locked -p div-cli` passed all 109 tests on
Ubuntu ARM64 under WSL, including
`packager::deb_packages_need_what_divs_own_programs_need`.

At `9a2dba68` the following command passed 172 tests on Ubuntu ARM64 under
WSL. Its first seven modules passed 113 tests on Windows ARM64. In the
larger Windows run the local installation lacks ARM64 `link.exe`, which
the Ninja stand-in test needs. That test builds a Rust executable.

```sh
python -m unittest tools.release.test_skia_archives tools.release.test_package_demos \
  tools.release.test_demo_arch tools.ci.test_msvc_toolset tools.framework.test_check_install_flow \
  tools.test_skia_prebuilt tools.ci.test_cargo_test_report tools.ci.test_check_skia_flags \
  tools.ci.test_skia_ninja tools.ci.test_check_platform_scoped_tests \
  tools.release.test_v02_packaging tools.release.test_windows_sdk tools.ci.test_pr_scope
```

`python tools/ci/check_skia_flags.py` checked 15 lists and
`python tools/ci/check_platform_scoped_tests.py` matched all 12 entries.
`python tools/accountability/audit.py --repository-only` passed after
`python tools/fidelity_data.py fetch`. The workstation audit also needs
the original screenshot pairs for 5,731 historical passes. Those files
were absent. No renderer, census or release qualification follows from
the package checks.

## Sources

Original changes using the repository's build profiles, package checks
and native workflow logs. No new Rust dependency or port.
