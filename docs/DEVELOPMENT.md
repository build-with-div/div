# Developing Div v0.2

The supported workspace is the Cargo workspace at the repository root. It
contains the one engine that the Rust API, headless rendering, the Windows and
Linux runtimes and the C ABI share. The engine is written in Rust and draws with
Skia, a C++ library.
A Chromium checkout is not required for ordinary builds.

Application interaction runs in native Rust through public `Document` and
`Element` methods and Rust event callbacks. Div does not execute JavaScript.
When a consuming app needs behavior provided by a browser element API,
implement that behavior in the shared Rust engine and expose a public Rust
method for the app to call directly. Include its state changes, geometry and
events; the app handles interaction with Rust callbacks.
WPT scripts may be read by offline qualification tools to identify a final
visual state; they are never run by Div. See the
[native interaction contract](v02/supported-platforms.md#native-interaction-api).

Closing an interaction gap requires a public Rust method and coverage from a
native consumer exercising its state changes, events, or rendered result.
An internal Engine method or a test fixture alone does not complete that work.

Implement browser-style element behavior as native framework behavior. The
consuming Rust application must be able to perform the operation directly,
without a script, script binding, or JavaScript glue. A WPT label such as
`needs_javascript` describes the reference test's source; it does not defer
the native API. Keep missing public operations recorded as implementation
gaps until a consuming Rust application verifies them.

The renderer matrix checks the comparison executable's embedded build source
against the current tree. Rebuild the `pixel-compare` package after source
changes; building an application example does not update that executable.
See [renderer executable source checks](renderer/renderer-build-identity.md).

## Prerequisites

- Rust 1.87 or newer.
- Python 3.12 or newer for generators and accountability tools.
- A C/C++ compiler, Ninja, pkg-config, Fontconfig/FreeType development files,
  and OpenGL headers for building rust-skia.
- On Linux UI builds: X11, xkbcommon, EGL/GLX, and related development
  packages.
- On x64 and ARM64 Linux, `div-ffi` uses Rustup's LLD linker. Install system LLD
  if your Rust distribution omits it. The Linux C and C++ verification
  scripts also use system LLD.

Ubuntu-family setup:

```bash
sudo apt-get install build-essential clang lld libclang-dev ninja-build pkg-config \
  python3 libfontconfig1-dev libfreetype-dev libgl1-mesa-dev libegl-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcursor1 libxi6
```

On ARM64 use native Rust. Check the host line in `rustc -vV` for
`aarch64-unknown-linux-gnu` on Linux or `aarch64-pc-windows-msvc` on Windows.
The commands below select Skia options for that host. Only x64 gets `-msse3`.

See [MSVC on Windows](#windows-msvc-on-x64-and-arm64) for the Windows prerequisites
and [macOS](#macos-on-apple-silicon) for those of a Mac.

## Build and test

How Skia is compiled decides pixels. Before the first build on Linux, set what
CI sets, or tests that compare with Chrome can fail; an app made by
`div new` has the same settings in its `.cargo/config.toml`:

```bash
export CC=clang CXX=clang++ CLANGCC=clang CLANGCXX=clang++
export FORCE_SKIA_BUILD=1 SKIA_NINJA_COMMAND=ninja RUST_MIN_STACK=4194304
SKIA_GN_ARGS=$(python3 tools/release/skia_archives.py flags) && export SKIA_GN_ARGS
```

The settings for Windows are [below](#windows-msvc-on-x64-and-arm64). For Vulkan,
keep `-DSK_USE_VMA` in the Skia compiler flags. The pinned Rust bindings
leave memory allocation to Ganesh. Skia compiles Vulkan Memory Allocator
with Vulkan support, but Ganesh needs this define to create the allocator.
Prebuilt Vulkan archives need the flag at compile time too.

Then:

```bash
cargo build --workspace --locked
RUST_MIN_STACK=4194304 cargo test --workspace --locked
cargo run --locked --package hello
cargo run --locked --package hello --features linux
```

The `hello` example is headless by default. With the `linux` feature it
opens a window. The example accepts `DIV_BACKEND=software` or
`DIV_BACKEND=opengl` to select how it displays processor-drawn frames.
Across Div apps, `DIV_RENDERER=processor` keeps a window on the processor.
Use `DIV_RENDERER=vulkan`, or `metal` on macOS, to request the graphics card
after the first software frame. See [window drawing](../site/src/content/docs/docs/rendering.md#window-drawing)
for automatic selection and fallback.

Tests that compare with a recording of Chromium need the DejaVu fonts it was
made with, on Ubuntu the packages `fonts-dejavu-core` and `fonts-dejavu-mono`,
and use no other font of the machine; a test says so when they are missing.
`text_raster_oracle` also depends on the machine's FreeType: its lists were
checked with 2.14.2, and it fails on the hosted Ubuntu 24.04 runner, which has
2.13.2 ([CI](CI.md#fonts-of-the-recordings)).
The whole workspace includes the comparison tools, which need much memory: while
you work on one crate, name it, for example `cargo test --locked -p div-layout`.
The workspace test command uses the same 4 MiB libtest worker-thread stack as
CI; a fragmented multicol integration case exceeds libtest's 2 MiB default.

The public Rust graph is versioned together, at the workspace's version.
Internal dependencies must keep that exact version, `version = "=X.Y.Z"`, plus
`path`, so local work and crates.io packages resolve the same graph.

## Interactive development

For a Div workspace example with scrolling or animation, try the
`dev-ui` profile after setting up the platform build. On Windows use

```powershell
cargo run --locked --profile dev-ui -p components-gallery --features windows
```

On Linux change the feature to `linux`. The example and component
code keep full debugging information. The framework and its dependencies
are optimized and retain file and line numbers in backtraces. Debug
assertions and overflow checks stay enabled. The first build takes
longer and uses a separate Cargo output directory. Subsequent edits
to the example reuse the compiled dependencies. To save disk space,
Div and external libraries skip the incremental compilation cache.
Examples and components still use it. When changing Div itself, use
the ordinary development profile for faster rebuilds.

Projects created with `div new` already optimize dependencies for
`div dev` and `cargo run`. When adding Div to an existing project,
copy the profile tables from the
[minimal application template](../crates/div-cli/templates/minimal/Cargo.toml.tmpl)
into the root manifest of your Cargo workspace. Merge any settings you
already have. Cargo's `"*"` override covers dependencies outside the
workspace. Div's own workspace lists its member crates explicitly in
`dev-ui` for that reason.

To compare the shipped build, use `cargo run --release`. On Windows or
Linux, setting `DIV_RENDERER=processor` for one run can also help
separate software and Vulkan presentation costs. Check animation and
scrolling in both modes. A busy animation can affect input handling even
when its element is outside the viewport.

## Generated contracts

Never hand-edit generated style, ABI, migration, or closure artifacts.

```bash
python3 tools/style/generate_properties.py --check
python3 tools/ffi/generate_ffi.py --check
python3 tools/release/generate_v02_contract.py --check
python3 tools/wpt/generate_sp20_closure.py --check
```

Run the generator without `--check` only when intentionally updating its source
schema. Generated output must be deterministic, checked in, and read-only clean
on two consecutive checks.

## Correctness gates

```bash
python3 -m unittest discover -s tools -p 'test_*.py'
python3 tools/conformance/verify_v02.py
python3 tools/performance/verify_v02.py
python3 tools/accountability/audit.py
python3 tools/ffi/verify_abi.py
```

The optional historical replay renders every archived ID to a temporary
directory and byte-compares it with the committed Div output. It records
how the renderer changed; those old Div images are not expected pixels:

```bash
cargo build --locked -p pixel-compare
python3 tools/accountability/verify_frozen_openui_pixels.py \
  --pixel-compare target/debug/pixel_compare --jobs 4
```

Do not add test-ID branches, reference substitution, hidden fallback, synthetic
geometry, text stripping, network access, or unclassified exclusions. Qualify
renderer changes against the pinned Chromium oracle at the required profiles.
Keep the archived Div images and their provenance intact; record replay
differences as historical changes, not renderer failures.

## Exact parity profile

The frozen Chromium-compatible raster environment was reproduced with a
Cargo profile of the maintainer workstation's pinned Chromium sysroot and
compiler paths, kept in the archived
Open UI repository. Hosted CI sets an
equivalent portable toolchain explicitly.

<a id="windows-x64-msvc"></a>

## macOS on Apple silicon

You need Xcode's command line tools (`xcode-select --install`), Rust, Python
3.12 and Ninja. Skia is compiled from source with the options of
`.github/workflows/macos.yml`, which this prints:

```bash
export FORCE_SKIA_BUILD=1 SKIA_NINJA_COMMAND=ninja RUST_MIN_STACK=4194304
SKIA_GN_ARGS=$(python3 tools/release/skia_archives.py flags) && export SKIA_GN_ARGS
cargo test --workspace --locked --exclude pixel-compare --features divui/desktop,divui/testing
cargo run --locked --package hello --features macos
```

The tests whose names begin with `mac_`, `multi_window`, `wake`, `popup_windows`
and `clipboard` need a desktop and take the focus for some seconds. Values that
come from Chrome on a Mac are in the `chromium-macos.json` files of
`tests/fidelity/fixtures`; the scripts `tools/qualification/capture_*_oracle.py`
record them. [Div on macOS](macos.md) says what is supported.

## Windows MSVC on x64 and ARM64

Windows is an experimental development baseline for the headless workspace,
the C ABI and the Python tooling. Pinned Chromium references are still
captured on Linux, in WSL or on a Linux host; Windows text pixels will be
qualified separately against Windows Chrome-for-Testing 147.0.7727.50.

Install Rust 1.94.1 for your architecture, Visual Studio Build Tools
with the C++ workload and Windows SDK, LLVM (clang, libclang and
`llvm-readobj`), Python 3.12 with `Pillow==12.2.0` and `clang-format==18.1.8`,
Ninja and Node 22. On Windows 11 ARM64 select the MSVC ARM64 C++ tools
and install ARM64 LLVM so that the compiler and libclang match native Rust.
Enable long paths for the checkout with
`git config core.longpaths true`. The repository's `.gitattributes` checks out
LF text regardless of `core.autocrlf`; clone auxiliary sources such as the
Chromium WPT sparse checkout with `git -c core.autocrlf=false`.

```powershell
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:Path = "$env:LIBCLANG_PATH;$env:Path"
$env:CARGO_TARGET_DIR = "$PWD\out\cargo-win"
$env:FORCE_SKIA_BUILD = "1"
$env:SKIA_NINJA_COMMAND = "ninja"
$env:RUST_MIN_STACK = "4194304"
$env:PYTHONUTF8 = "1"
$env:SKIA_GN_ARGS = python tools/release/skia_archives.py flags
cargo build --workspace --locked
cargo test --workspace --locked
cargo build --locked --package div-ffi
python tools\ffi\verify_abi.py --library "$env:CARGO_TARGET_DIR\debug\div_ffi.dll"
python tools\ci\check_platform_scoped_tests.py
```

Linux's `SKIA_GN_ARGS` ends with `-O2`, the level Chromium compiles Skia with.
Off Windows, rust-skia passes Cargo's `-O<level>` after Skia's own `-O3`, so
without it a dev build compiles Skia at `-O0`. On Windows rust-skia passes no
level, and Skia's release configuration compiles with `/O2`, so Windows leaves
`-O2` out.

Windows adds `/clang:-ffp-contract=off`, as Chromium
compiles everything (`build/config/compiler/BUILD.gn` at 147.0.7727.50):
rust-skia builds Skia with clang-cl, which otherwise fuses multiply-adds in
Skia's AVX2 raster code, and Skia's own GN turns contraction off for clang on
other platforms only. `crates/div-cli/src/skia.rs` holds both profiles.

`PYTHONUTF8=1` is required: the generators read UTF-8 sources and Windows
otherwise defaults to the ANSI code page. `pixel-compare` finds Python through
`DIV_PYTHON`, then `python3`, `python` and `py -3`, rejecting the Windows
Store launcher alias. Use a short `CARGO_TARGET_DIR` such as `out\cargo-win`
to stay below path-length limits inside the Skia build.

Windows text references come from the pinned Windows Chrome-for-Testing
147.0.7727.50 `win64` build, unpacked to
`out/chrome-win/win-147.0.7727.50/chrome-win64/` from
`https://storage.googleapis.com/chrome-for-testing-public/147.0.7727.50/win64/chrome-win64.zip`.
`tools/qualification/windows_chrome.py` verifies its SHA-256 before launch.
`python tools/qualification/probe_windows_text_oracle.py --output <file>`
remeasures every Windows text scenario; tests that use the deterministic
aliased raster configuration are measured with Blink's `NoFontAntialiasing`
feature. Windows decodes WOFF and WOFF2 application fonts before DirectWrite.

The Win32 desktop runtime is behind the `windows` feature, the counterpart
of `linux`:

```powershell
cargo run --locked --package hello --features windows
python tools\ffi\verify_native_window.py --library <target>\debug\div_ffi.dll --protocol win32 --backend software
```

Build `div-ffi` with `--features windows` before running the native window
consumers. `tools/platform/verify_windows_uia.ps1` drives the `accessibility`
example through UI Automation, as a screen reader would:

```powershell
cargo build --locked --package accessibility --features windows
pwsh -NoProfile -File tools\platform\verify_windows_uia.ps1 -Executable <target>\debug\accessibility.exe
```

`tools/release/build_v02_windows.py --library-dir <target>\debug --smoke`
packages the DLL, import library, headers and CMake configuration into a
deterministic zip and builds a C consumer from the extracted archive.

Tests whose expected values come from the Linux oracle, its FreeType raster or
its Fontconfig font resolution are marked
`#[cfg_attr(not(target_os = "linux"), ignore = "linux-oracle: <reason>")]`.
They still compile on Windows and still run on Linux, so the Linux gate is
unchanged. `tools/ci/check_platform_scoped_tests.py` requires the marked set
to equal `docs/v02/generated/windows-pending-tests.txt` exactly and rejects
unconditional or malformed markers; `--write` regenerates the ledger. Remove entries
from the ledger as Windows-native references qualify them; never add a test
whose expected value is platform-independent.

## Shared prebuilt Skia (Windows)

Each target directory otherwise compiles Skia itself, once per Skia feature
set. `tools/skia_prebuilt.py` compiles it once and lets every worktree
install that build through rust-skia's binary cache
(`FORCE_SKIA_BINARIES_DOWNLOAD` with a `file://` `SKIA_BINARIES_URL`). The
archive is a byte copy of the libraries and `bindings.rs` of a
normal from-source build with the same inputs, so pixels do not change. (Two
from-source builds already differ, but only in object timestamps and the
debug-info path of their output directory.) The
[setup track record](progress/tracks/setup.md) has the proof.

```powershell
# first set the CI Skia variables above
python tools\skia_prebuilt.py build    # once per set of build inputs
$env:CARGO_TARGET_DIR = "$PWD\out\cargo-target"
python tools\skia_prebuilt.py env | Out-String | Invoke-Expression
cargo test --locked -p div-paint
```

Archives live in `<shared out>\skia-prebuilt\<rev>-<hash>\`, where the
shared `out` is `DIV_SHARED_OUT` if set, else `out` of the outermost main
checkout: a clone kept under another checkout's `out\` folder, and its worktrees,
use that outer `out`. rust-skia's
key names only the rust-skia commit, target and Skia features, so the
directory also hashes `SKIA_GN_ARGS`, `SKIA_DEBUG`, the compiler variables and
the `clang` version: a changed input finds no archive instead of a stale
one. Rerun `env` after changing any of them in a shell.

When `VCToolsInstallDir` is set (vcvars sets it), the script compiles Skia
against that MSVC toolset. Skia's GN build otherwise takes the highest
toolset under its Visual Studio, whatever cc-rs, rustc and clang use. The
version goes into `SKIA_GN_ARGS` as `win_toolchain_version`, so it is part of
the archive inputs. CI's windows-msvc job pins `14.44.35207` this way, the
toolset of VS 2022 Build Tools 17.14 that local builds use. Run
`python tools\ci\msvc_toolset.py verify` to check that clang compiles against
exactly the pinned toolset. With the forced
download, a missing archive fails the build ("Downloading of binaries was
forced but failed") rather than compiling a different Skia; then run
`build` with the cargo arguments that failed, for example
`python tools\skia_prebuilt.py build check --locked -p pixel-compare --features ganesh-gl`.
The default, `check --locked --workspace --all-targets`, covers the
workspace's own feature set, which `cargo test -p div-paint` and
`cargo build -p pixel-compare` also request.

The script is Windows-only. On Linux rust-skia also passes Cargo's
`OPT_LEVEL` to the Skia compiler as `-O<level>` and leaves it out of the key,
so one archive could reach both dev and release builds with different code.
Linux and WSL keep compiling Skia from source. CI's Linux jobs reuse Skia
through another tool, which reads the optimisation level from the build files
(see [Compiled Skia](CI.md#compiled-skia)).

New projects of `div new` install other archives, of which there is one for all
profiles on Linux too: see [The finished Skia](skia-archives.md).

The archive saves the Skia compile only (about 3 minutes on 24 cores, and
about 140 MB per feature set). Most of a target directory is Rust: the
shared `out\cargo-win-a8` holds about 35 GB in `debug\deps`. Each worktree
still needs its own target directory, because concurrent builds in one
directory wait for each other's lock and rebuild each other's crates.

The `windows-msvc` CI job uses the same archives through
`python tools/skia_prebuilt.py --cache-dir out/skia-prebuilt cargo -- <cargo args>`,
which runs one cargo command with them installed. When no archive exists
for the feature set that command requests, it compiles Skia from source in
that command (as `FORCE_SKIA_BUILD` does) and packs the result, so later
commands and later runs install it. After every command it checks each
installed archive's files against the hashes of the build that produced
it. The job keeps `out/skia-prebuilt` in the GitHub Actions cache under the
inputs hash and `Cargo.lock`.

## Fuzzing and sanitizers

The isolated `fuzz` workspace has targets for the CSS, SVG, image and font
readers, for changes of the tree with layout and paint, for text editing and
events, and for the C interface ([list](../fuzz/README.md)). Scheduled CI runs
these with a pinned nightly and also runs Miri plus address, leak, and
undefined-behavior sanitizers. See [CI](CI.md) and
[hardening](v02/hardening.md).

## Commits and historical code

Keep changes scoped and run `git diff --check`. Renderer closure waves use the
Chromium comparison matrix before commit and record the optional historical
replay separately. The GN/C++ Blink backend, `openui-build`,
`openui-sys`, and the SP2 Skia experiments stay in the archived Open UI
repository; they are not part of Div.
