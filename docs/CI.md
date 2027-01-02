# Continuous integration and release gates

CI covers the Cargo workspace at the repository root. The workflows have
read-only repository permissions unless a tag job explicitly needs an
attestation identity.

## Pull-request gates

The CI, Format Check and v0.2 Hardening workflows accept PRs targeting `main`.
Use one PR at a time and merge it before starting the next task. Push-only
checks remain restricted to `main`. The user explicitly accepted the
17 October experimental baseline with its documented native clipping failure.
That test,
`actual_native_scrollbar_frames_are_clipped_independently_of_track_and_thumb_ink`
in `crates/div-engine/tests/native_resize_control_clip.rs`, now passes in
both the `rust-parity` (Linux) and `windows-msvc` jobs (`main` CI run
43775715818 at `dd8ba04`). The baseline does not turn failing checks green or
waive release gates.

`.github/workflows/ci.yml` runs:

- formatting and the locked Rust renderer/framework/ABI suites;
- an integrity check of the 5,731-image historical Div archive and an
  audit of its old comparison policy; old image replay is diagnostic only;
- generated style, C ABI, migration, and SP13-R through SP20 closure checks;
- versioned renderer profiles, author-style inventory, and offline disposition
  checks for Chromium WPT files that contain scripts;
- Python porter/closure tests and the 7/7 repository audit;
- C ABI export/layout checks plus C and C++ consumers;
- application conformance and performance artifact validation;
- the Windows MSVC headless build, tests, ledger and C ABI checks
  (`windows-msvc`);
- the reviewed-lockfile dependency audit (`dependency-security`), a separate
  job so an advisory never hides the Rust test results. It denies warnings
  and accepts only the dated, reviewed exemptions in
  `tools/release/check_dependency_security.py`, so it fails on any other open
  RustSec advisory; the release workflow keeps the same gate before any
  artifact is built.

Since 16 October 2026, RustSec has published informational unmaintained
notices RUSTSEC-2026-0370, 0371 and 0372 for `zvariant`, `zbus_names` and
`zvariant_derive`, which merged into `zbus` 6.0. Every published
`accesskit_unix`, `accesskit_atspi_common` and `atspi` release still requires
`zbus` 5 (and `zbus` 6 requires Rust 1.89, above the 1.87 MSRV). On
25 October 2026 these three notices received a reviewed exemption that
expires on 25 January 2027 and fails the gate once it is unused; see
the review record `dependency-audit-zbus-exemption-2026-10-25.md` in the
archived Open UI repository. Checked again on 30 December 2026: the notices
stay, because the newest releases (`accesskit_unix` 0.24.2, `atspi` 0.30.0)
still require `zbus` 5. The `zbus` 5 releases still get repairs: 5.19.2 of
29 December 2026 has those of RUSTSEC-2026-0724 and RUSTSEC-2026-0741, and
5.19.3 has that of RUSTSEC-2026-0752.

`cargo audit` compares only packages from crates.io with the advisories. It
skips the crates under `vendor/`, so its pass says nothing about their code,
and a new notice about one of them does not show up.

`.github/workflows/hardening.yml` additionally runs the 43-scenario application
suite, Linux C API tests, and real Rust/C/C++ windows under Xvfb with software
and Mesa OpenGL presentation. A headless Weston session runs the Rust and
C/C++ consumers through XWayland with software presentation. Xvfb alone gives
no window the system's focus; two more steps start openbox first and require
it, for the C and C++ windows and for a page that xdotool clicks and types into.

## What a pull request runs

The merge queue, `main` and the weekly run always run every job of the CI
workflow in full, so nothing reaches `main` without them. A pull request's own
run leaves the heavy jobs that its change is unlikely to break to the queue:

| Changed files | `rust-parity` | `windows-msvc`, `cli-template` |
| --- | --- | --- |
| only `docs/**/*.md` or Markdown at the top level | left to the queue | left to the queue |
| shared code, tools, fixtures | full | left to the queue |
| platform code, CI, the CLI, dependencies | full | full |

Platform code is `crates/div-platform`, any Rust file with a condition for
Windows (such as `cfg(windows)` or `feature = "windows"`, before or after the
change), and any path with `windows` or `win32` in it, such as a Windows
fixture. CI, the CLI and dependencies are `.github/`, `tools/ci/`,
`tools/framework/`, `tools/platform/`, `crates/div-cli/`, `Cargo.lock`, every
`Cargo.toml` and `build.rs`, `.cargo/`, `vendor/`, `tools/skia_prebuilt.py` and
`tools/ffi/verify_native_window.py`.

All other required checks always run. A job left to the queue still runs, so its
required check reports a result: after its checkout it asks
`tools/ci/pr_scope.py`, prints why it stops, and ends within seconds. A green
check on such a job says nothing about Windows; its notice in the run's summary
says so. If the decision fails, the job runs in full.

**To run everything on a pull request,** add the label `full-ci` and re-run the
jobs. Do that when a change could behave differently on Windows without touching
the files above, for example in text layout or in the C API. A failure that first
shows in the queue takes the pull request out of it.

A pull request that changes only documentation does not start the hardening
workflow, which has no required check.

## Fonts of the recordings

Where a recording of Chromium on Linux has text in a system font, the font is
one of eight faces of DejaVu 2.37. A test that compares with one and looks up a system
font has `mod recorded_fonts;` (`crates/divui/tests/support/recorded_fonts.rs`).
It gives the test process a Fontconfig file of its own, with those faces and
the rules of the machine that recorded, so the machine's other fonts do not count. The jobs
that run such tests install `fonts-dejavu-core` and `fonts-dejavu-mono`.

Skia draws system fonts with the machine's FreeType, where Chromium brings its
own. The lists of `text_raster_oracle` were checked with the package of Ubuntu
26.04, FreeType 2.14.2. `rust-parity` runs on Ubuntu 24.04, so its tests get that
package's library from `.github/actions/tested-freetype`, one version by its
hash. Nothing is built with it or installed.

Two frames of `everyday-css-paint-v1` have their own numbers on AMD CPUs, by the
rule of `canvas-traces-v1`: the class comes from the CPU's reciprocal estimate,
and an unknown class fails. The numbers are the same on Linux and on Windows.

## Compile settings

`rust-parity`, `windows-msvc`, `components-rust` and hardening's
`conformance-and-platform` set two variables that change the cost of a build, not
the code it tests:

- `CARGO_INCREMENTAL=0`: a runner never continues an earlier build of this
  repository's crates.
- `CARGO_PROFILE_DEV_DEBUG=line-tables-only`: panics and backtraces keep their
  files and lines, and Windows still writes the PDB that the SDK check packs.

Optimisation levels, debug assertions and overflow checks are Cargo's defaults.

## Compiled Skia

rust-skia's build script compiles Skia from source. Cargo runs that script
again for every set of features, profile and lockfile, so one job used to
compile the same Skia three to five times, at 6 to 12 minutes each. Two tools
prevent that. Both keep the bytes that a from-source build of the same inputs
produced, because pixel tests are exact, and neither changes a Skia flag.

| Job | Tool | Archives |
| --- | --- | --- |
| `rust-parity`, `components-rust`, `api-reference` | `tools/ci/skia_ninja.py` | `skia-ninja-v1-Linux-dev-*` |
| `cli-template (ubuntu-24.04)` | `tools/ci/skia_ninja.py` | `skia-ninja-v1-Linux-app-*` |
| `cli-template (windows-2025)` | `tools/ci/skia_ninja.py` | `skia-ninja-v1-Windows-app-*` |
| `conformance-and-platform` (hardening) | `tools/ci/skia_ninja.py` | `skia-ninja-v1-Linux-hardening-*` |
| `windows-msvc` | `tools/skia_prebuilt.py` | `skia-prebuilt-v1-*` |

**`tools/ci/skia_ninja.py`** puts an executable called `ninja` ahead of the
real one on PATH. The jobs and the generated apps keep naming `ninja`, and GN
still writes the build files from their own flags. When rust-skia then runs
ninja, the stand-in looks for an archive of the same build. It copies the
libraries from it, or runs the real ninja and stores the result. The Rust
bindings compile in every build.

An archive is used only if all of this is equal, and none of it is declared by
hand:

- every ninja file GN wrote, byte for byte, which holds each command with its
  optimisation level, flags, features and paths. rust-skia adds Cargo's
  opt-level to Skia's flags on Linux without putting it in its own binary key;
  here it is part of the identity;
- the compilers and archivers, by content, version and header search path;
- the environment variables that change their output;
- the content of every file the stored build read: about 3,600 sources and
  headers, the system's included. A runner image that updates one of those
  headers causes a source build; one that updates anything else does not.

If something differs, or an archive is damaged, Skia compiles from source. The
last step of each job prints what every Skia build did and why, for example
`restored in 2 s: ...` or `compiled from source in 390 s, because the closest
archive differs in: ninja obj/skia.ninja`.

A run saves its archives only when it compiled something new. Those of `main`
serve every pull request and the merge queue; those of a pull request serve
that pull request only. The merge queue saves none, because nothing can read
them once its branch is gone. A cancelled job saves what it had finished, but a
cancelled compile leaves nothing to save, so a CI run on `main` is not cancelled
when the next merge arrives.

**The audit.** Once a week, and when started by hand, the CI and hardening
workflows compile Skia from source even where an archive matches, and fail if
the two differ. (Windows objects carry the time they were compiled, which the
comparison leaves out.) This also covers what no compiler cache can see: a new
header that hides one the stored build read.

**Not cached:** the `target` directory of the hardening job. It took 4.7 GB for
each pull request, against 10 GB for the whole repository, so the entries
evicted each other and everything else, and 2 of 30 runs found one.

### Tests without debug assertions

A test of behaviour that only a release build has need not build a release.
Override the profile of the crate under test:

```bash
cargo test --locked --package div-dom \
  --config 'profile.dev.package.div-dom.debug-assertions=false'
```

This turns `debug_assert!` and `cfg(debug_assertions)` off in that crate and its
tests, and recompiles only that crate and its dependents. Overflow checks stay
on unless the override also sets `overflow-checks=false`. Skia comes from the
`dev` archive. Such a step belongs in `rust-parity`, after "Run parity-relevant
Rust tests".

## API reference

`.github/workflows/api-reference.yml` builds the reference of `divui`,
`div-components` and `div-macros` with every rustdoc warning as an error, and
keeps the pages as an artifact of the run. The site workflow also calls
this workflow and stages that run's artifact at `/api/` in the full preview.
The cover stays independent. To run the same check on your machine, use

```bash
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps -p divui -p div-components -p div-macros \
  --features divui/desktop,divui/dialog,divui/menu,divui/notification,divui/tray,divui/http,divui/websocket,divui/testing
```

## Finished Skia for new projects

`.github/workflows/skia-archives.yml` is started by hand only. It compiles Skia
on x64 and ARM64 Windows and Linux with the options of a new project, packs
it with its licence texts and builds an app with each archive on a fresh
runner of the same architecture with Ninja and clang out of reach. It
publishes nothing. [The finished Skia](skia-archives.md) has the steps after it.
`cli-template` does not use these archives: it checks the route from source.

## Install flow

`.github/workflows/install-flow.yml` follows the getting-started guide on
fresh x64 and ARM64 machines. Linux uses empty Ubuntu 24.04 containers.
Windows uses Server 2025 on x64 and Windows 11 on ARM64.
`tools/framework/check_install_flow.py` reads the
commands and the Linux packages from the guide itself, so a guide that no longer
works fails the run. It installs the CLI from GitHub at one commit, runs
`div doctor`, creates an app, checks that the app is pinned to that commit,
builds it, checks the architecture in the output folder name and executable
header, then moves the program and requires a nonblank first frame.

Each system runs twice. `any` is what a user gets: the
[finished Skia](skia-archives.md) once `skia-archives.lock` has one, and the app
must then use it; until then Skia from source. `source` follows the guide's
section about compiling Skia, so that route stays tested.

Nothing is cached, so the times in the run's summary are what a newcomer waits.
The report and the picture are artifacts. The workflow runs weekly, on `main`
when the CLI or the guide changes, and by hand:

```bash
gh workflow run install-flow.yml --ref main -f commit=<40-digit commit>
```

The commit must be on GitHub. An empty `commit` means the head of `--ref`.

## ARM64

`.github/workflows/arm.yml` runs on native Windows 11 ARM64 (MSVC) and
Ubuntu 24.04 ARM64 (glibc). It checks the Rust host and tests the workspace,
including the desktop examples, CLI, C ABI and WPT translations. It builds
the other tests first so the large `pixel-compare` test can compile on its
own. The logs and failure summary are artifacts even on failure.

Each runner builds the workspace with the native desktop feature. Nine Rust
examples exercise windows, background tasks, menus, dialogs, the tray,
clipboard and local HTTP and WebSocket servers. The same jobs check the C
exports, build and run the C and C++ examples and open windows using the
software backend. A presentation test checks the first software frame on each system.
On Linux, Xvfb and Mesa also exercise OpenGL presentation and recovery
from a failed present. The multi-window test exercises both backends.
Separate tests cover the clipboard, wake and display errors. File dialogs
and notifications use a private D-Bus session. Openbox provides focus for
typing, switching windows, popups
and the C and C++ windows. On a private desktop Windows tests window
resizing, maximizing, fullscreen and restoring the previous size. It drives
the accessibility example through UI Automation with both software and
automatic backend selection, unpacks a test SDK into a temporary directory
and runs a CMake consumer. A new Rust app must select the Skia
profile for its host, build and draw a first frame. A separate check exercises
`div dev` and live CSS changes.

This runs for pull requests touching the paths listed in the workflow,
including native platform code, the CLI, the C ABI and build inputs. It is
also available by hand with `gh workflow run arm.yml --ref main`. The
workflow does not measure Chrome fidelity or qualify a release.

## macOS

`.github/workflows/macos.yml` runs for pull requests that touch the paths listed
in it, mostly native platform code, and by hand. It is no required check. Its
runners have Apple silicon and macOS 26, the system on which Chrome was recorded
for [the comparisons](macos.md#compared-with-chrome-on-a-mac).

Two jobs share the workspace, because one runner's disk does not hold all test
programs: one has the framework's crates, the other the components, the examples
and the C library. Each compiles test programs and examples separately. A broken
example leaves the job red and the tests still run. If a test program fails
to build, `tools/ci/ready_tests.py` runs the executables Cargo reported from
that build in their package directories. The summary lists build errors.
Documentation tests and the `window_costs` memory check run separately.

- **Framework:** it also creates an app from the default template, tests it,
  draws its first frame and packages it as an `.app`.
- **Components, examples and C:** it also opens the examples, drawn by the
  processor and with Metal, and runs the C and C++ consumers with their windows.

Some tests need the screen: `multi_window`, `wake`, `popup_windows` and the tests
whose names begin with `mac_` open small windows, and `clipboard` writes a line
and puts the old text back. The run's summary lists the
failed tests by crate (`tools/ci/cargo_test_report.py`); logs and pictures are
artifacts, kept for 14 days. Skia is compiled from source each time. A red run
fails nothing else. `pixel-compare`, whose compiler needs over 11 GiB, is not
built there.

```bash
gh workflow run macos.yml --ref main
```

## Scheduled hardening

Weekly/manual jobs use pinned `nightly-2026-09-01` for:

- Miri checks for C opaque-handle kind, thread, destruction, and token reuse;
- Rust address and leak sanitizers at the C ABI boundary;
- C/C++ undefined-behavior sanitizer consumers;
- every libFuzzer target of `fuzz/targets.txt`, 30 seconds each.

Failures block release even when they do not run on every pull request.

Pixel release qualification separately requires a complete, clean-source,
zero-tolerance four-profile matrix against the pinned Chromium oracle. The
historical archive check and a green pull-request workflow do not establish
that result. See the [renderer contract](renderer/contract.md).

## SDK workflow

`.github/workflows/release.yml` builds the unpublished Linux SDK for C and
C++. Start it by hand. Both x64 and ARM64 go through the same steps.

1. Verify source contracts and crates.io package contents.
2. Build the SDK twice with a fixed source epoch and compare hashes.
3. Build `.deb` and `.rpm` packages.
4. Install each package on Ubuntu or Fedora and compile and run the packaged
   C example. Debian consumers also open C and C++ windows on X11 (software
   and OpenGL) and XWayland (software).
5. Upload checksums, SBOM, provenance, detached symbols and artifacts.
6. Produce keyless signatures and GitHub attestations when started on a
   `v0.2.` tag.

The workflow does not publish crates.io packages automatically. Compatible
crates must be published in the dependency order documented in
`docs/v02/packaging.md` after every final gate is recorded.

## Demo package

`.github/workflows/demo-package.yml` is started by hand only. It uses the
same five native runners as the [Skia archives](skia-archives.md). It verifies
the Rust host and selects that target's Skia flags and licence texts. It builds
the demo programs, packs them with
`tools/release/package_demos.py`, unpacks the archive again and lets every
program draw its first frame. A program that keeps files gets a folder beside
the pictures for them, not the user's. For Linux the packer runs `strip`
from binutils on temporary copies. It checks the programs before and after
stripping. The workflow uses `readelf` to check the unpacked programs for
remaining static symbol tables. For macOS `div build` makes the apps that Finder
opens, and the packer takes them as they are, because a change would break their
signatures; it has `codesign` check those before and after. The archive and
its SHA-256 sum are artifacts of the run, kept for 14 days. It makes no release,
uploads nothing elsewhere and can only read the repository. For a release, the
archives of a run on the released commit are attached to it by hand.

The x64 artifacts keep the names `div-demos-windows` and `div-demos-linux`.
The ARM64 artifacts add `-aarch64`, also `div-demos-macos-aarch64`. The file inside
each artifact names the Rust architecture. The packer checks that architecture in
every PE, ELF or Mach-O header, including after unpacking.

An archive holds the programs, a README, `LICENSE`, `NOTICE` and
`THIRD-PARTY-NOTICES.txt`: every package that Cargo's locked graph links into
the programs, the libraries in Skia's build and the Rust standard library, each
with its licence texts. The packing stops when

- something has no text for its licence, or its text waits for a decision in
  `licensing/package-texts.toml`;
- a row of `licensing/dependencies.toml` about something inside the programs
  waits for a decision;
- a package has a file that the search below takes for one under a copyleft
  licence, and no approved entry names it;
- a source file of a package has a copyright line that is in none of the texts
  packed for it;
- a program needs a system library that nobody has looked at, or was built with
  another Rust;
- a program still holds the source path of a crates.io package that the notices
  do not list;
- a program is missing, opens a console window, or holds paths of a person's
  own account; or a text names a folder of the machine.

An approved entry is checked like any other, and the notices name each such file
whatever was decided.

**Which open rows of `licensing/dependencies.toml` stop it.** `texts` and `pack`
list every row there that waits for a decision. Two fields of the row say
whether it is about something inside the programs:

- `ships = false`: it is not, for example a tool that only builds the site. The
  row is listed and does not stop the packing. A row without the field counts
  as shipping. So does an `[[exception]]` row for a crates.io package that
  Cargo's graph links into the programs, also with `ships = false`.
- `skia_library = "libpng"`: it is about this library in Skia. `pack` looks
  whether the library is in Skia's build, and that decides, whatever `ships`
  says. `texts` runs before the build, so there the first rule holds.

In these rows, unless they have `skia_library`, nothing checks `ships = false`,
and the packer relies on it: a row for an npm package; a `[[licence_file]]` row,
which is about a file inside a package, even when Cargo's graph links that
package into the programs; and a `[[bundled]]` row.

**What the look inside the programs can find.** It searches each program for
paths such as `index.crates.io-.../NAME-VERSION/`, which the compiler leaves
behind for messages about errors. So it finds a package from crates.io, and only
if such a path is still in the program. It does not see a package that left no
path, nor one from a git repository or a local folder. On 26 December 2026
Cargo's graph linked 113 packages on Windows and 167 on Linux, the demos
included. The search saw 33 of them in the eight Windows programs of that day,
and 74 in two Linux programs that were built before Div dropped its Wayland
packages. It is a second look, for a program that was built together with
something else; the list itself comes from Cargo's graph.

**What the look at the source files can find.** It reads each file of a package
that is source code by its suffix, also those for other systems, and finds two
things:

- Lines that name a year or a holder after "copyright". It compares them with
  the texts.
- Files that place themselves, or a part of them, under a copyleft licence. It
  knows an SPDX line, "under the terms of", "licensed under" and the like
  followed by the name of such a licence, and the opening sentences of the GPL
  and MPL notices. It does not find a file that says it in other words or only
  names the licence. Licence files are searched for the same words, and a file
  that is called after a licence of the GPL family counts by its name.

It does not find a comment that names an origin without a copyright line, such
as "based on" and a link. `licensing/package-texts.toml` has entries for four
packages with such comments, found by hand: `skrifa`, `fastrand`, `libc` and
`zvariant`. There can be others.

It does not read tests, examples, documentation and README files, scripts and
data files, the sources of Skia and of the libraries in it, or the source files
of a package that carries a file named after a copyleft licence; the notices say
so for such a package.

Licence texts are looked at before the long build, so that a missing one or an
open decision is reported early:

```bash
python3 tools/release/package_demos.py texts --system linux
```

This covers all libraries that Skia's build can have included.

The input `test-package` packs all the same. The archive's name and its README
then say that it is not for sharing, and the README lists what is wrong.

## Screen readers and input methods

Start `.github/workflows/assistive.yml` by hand before a release. It runs
only on GitHub-hosted Windows 2025, Windows 11 ARM and Ubuntu 24.04 images. The drivers send
real keystrokes and change input settings. Keep them off personal desktops.

| Input | Default | Effect |
|---|---|---|
| `nvda` | true | Windows, portable NVDA 2026.3.3 with the silent synthesizer |
| `orca` | true | Ubuntu's Orca under Xvfb and Openbox with a private session bus and a speech service that records text |
| `narrator` | false | Windows 11 ARM Narrator, last phrase only, without timings |
| `ime` | both | Try Japanese and Chinese on `linux`, `windows`, `both` or `none` |
| `windows_ime_host` | windows-2025 | Run Windows input trials on x64 or select `windows-11-arm` to try the client image |
| `only` | empty | All eight reader scenarios, or names from `tools/assistive/steps` without the extension, e.g. `signup,todo` |
| `programs` | empty | Build all seven programs, or supply the ID of a trusted earlier run of this workflow to reuse its builds for a driver change |

Use a fresh build for release evidence. The program artifacts last seven
days. Each `assistive-results-*` artifact lasts fourteen days and identifies
the program and driver commits separately. The browser, reader, raw reader
logs and browser profile stay on the disposable runner. The downloads are
checked by `tools/assistive/prepare.py`. Ubuntu packages come from the image's
signed repositories and the job records their versions.

The same reader tries each demo and its small HTML counterpart in Chrome
for Testing 147.0.7727.50. Each text file pairs what the reader said after
each step. Use `differences.txt` to find the steps to review and
`*-keys.json` to see intervening keys during a search. The job summary counts
equal and differing paired steps by demo and scenario, excluding headings and
one-sided commands. A missed search or a reader log warning such as an audio
initialization error stays in `problems.txt` for review. A reader or program
that fails to run, silence throughout a scenario, or any change to a reviewed
transcript in `tools/assistive/expected/<reader>/<scenario>.txt` fails the
reader check. Div and Chrome can differ in a reviewed pair. Success alone
does not establish that the announcements are useful. See the
[review instructions](../tests/assistive/spoken/README.md).

On Ubuntu, each install prints `apt-cache policy` and names packages with no
candidate. Orca and IBus install separately after the shared X packages.
The job saves the installed reader and input method versions in `packages.txt`.
IBus uses Mozc (`mozc-jp`, active on launch) and `libpinyin` in a separate
X session. Check `ibus-engines.txt` for the engines the daemon registered.
Compare `ibus-daemon.txt` and `ibus-trials.txt` with the GTK entry's
`ime/<language>/gtk/entry.jsonl`. The driver checks the selected engine
before opening any client, with GTK focus, after two seconds and after
Ctrl+Space. It reports engine processes and reads back the selection before
typing in each demo control. A failed selection leaves composition untested.

For Orca, correlate the Unix timestamps in `atspi-events.jsonl` with the
key times and opening process ID in `orca/*-keys.json`. The observer records
window activation, focus, name changes and active descendants independently
of speech. The Chrome comparison requests sticky focus mode for controls
outside Markdown and removes only exact phrases of the pinned browser's
testing infobar. A key that reaches the browser UI still needs review.

All seven Linux input trials, including the repeated Japanese name field,
launch without `IBUS_ADDRESS`. D-Bus activation gets the Xvfb display
before the daemon starts. Check `packages.txt` for the service file and
`ibus-portal.txt` for the bus owner, process, context interface and calls.
Each control's `route.txt` must show only `portal`. Its `errors.txt` records
the key decisions. A fallback to winit fails the portal check.
The GTK log records the same spelling and conversion keys. A successful
composition still needs visual review.

Windows Server 2025 builds the x64 programs and runs NVDA and, by
default, the Windows input trials. A separate
`windows-11-arm` job uses those programs under emulation or downloads the
same verified `programs` artifact. It has 40 minutes for the selected
Narrator and optional ARM IME checks. Narrator starts and stops through
Ctrl+Windows+Enter. Its artifact is `assistive-results-windows-client`.
For each language it logs capabilities before and after setup, installs
Basic only if absent and supplies the Microsoft input profile before
applying the language list. The trial checks the focused thread's layout.
Each language has six minutes. Before, install, after and profile setup
have 15, 165, 15 and 30 seconds respectively. A servicing timeout still
allows the profile and fields to run. Each field has 34 seconds, including
up to 13 seconds for focus and engine selection and six seconds per
subsequent phase. Look in `ime/<language>/<phase>/result.txt` for setup
and in each control's `steps/` directory for individual operations.
Check `ime/<language>/<control>/result.txt` against the
event log. Compare the demo's pictures at preview, conversion, Escape and
commit. Check the composing underline and compare the candidate window's
position in `positions.json` with the caret in the demo. The automated checks
cover events and values. They cannot certify those visual details.

## Local source checks

```bash
python3 tools/ci/check_rust_format.py
cargo test --workspace --locked

python3 tools/release/build_v02_linux.py --verify-source
python3 tools/ffi/verify_abi.py
python3 tools/accountability/audit.py
git diff --check
```

`cargo fmt --all --check` can pass when rustfmt crashes, and it does not reach
every tracked file. `check_rust_format.py` (Linux only) formats one file at a
time under a memory limit and accounts for each one it leaves out.

## Evidence rules

Hosted repository-only audit confirms committed result metadata but does not
replace the full local audit with PNGs. A focused render overwrites
`summary.json`; preserve the authoritative full result unless the focused run
is intentionally replacing it. Performance results are qualifying only when
their artifact names the checked-in reference-machine profile and sets
`qualification: true`.
