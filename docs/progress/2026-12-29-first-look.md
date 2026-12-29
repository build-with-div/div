# Starting the release demos

## Windows diagnostics

`divui` reports errors from app construction and the window loop. With no
console or redirected standard error, a Windows app shows a system message
box with the reason and a next step. `div::run_main` extends this to earlier
setup in Notes, Settings and Motion. Panics that escape still unwind.
Document error handlers keep precedence for contained panics. Headless PNG
renders open no dialog.

On Windows the two tests for the destination and message failed before the
change. `cargo test --locked -p divui --features windows,async --lib --test app_resilience`
passed 226 unit tests and six integration tests, with one existing ignored
test. The tests use a recording callback. The native dialog was not opened.
`cargo test --locked -p notes -p settings -p motion --features windows`
passed 20 tests, with one existing timing test ignored.
On Linux the runner reported success for
`cargo test --locked -p divui --features linux,async --lib startup::`,
`cargo test --locked -p divui --features linux,async --test app_resilience`
and `cargo test --locked -p notes -p settings -p motion --features linux`.

## Executable resources

The eleven demos use the icon encoder of `div build`. On Windows with MSVC
the shared build script links nine sizes of the Div app icon and a version
resource. Each demo's Cargo manifest supplies the display name and version.
Notes, Settings and Log Viewer declare 0.2.0. The others declare 0.1.0-alpha.1.
“Div contributors” is the company in the file details. The files are unsigned.

Before the change Windows found no icon in Todo and the manifest check
failed for all eleven demos. Windows verification after the change passed
with these commands.

```
cargo build --locked --features windows -p components-gallery -p chart-dashboard -p markdown -p canvas-board -p signup -p motion -p notes -p settings -p log-viewer -p canvas-game -p todo
cargo test --locked -p todo --features windows
cargo test --locked -p div-cli --bin div icon::
python -m unittest tools.release.test_package_demos.Repository tools.release.test_package_demos.Packages tools.release.test_package_demos.Programs
```

All eleven debug builds linked. Three Todo tests passed, including a Windows
read of the icon group and the file details. Six CLI icon tests and 20
packaging tests passed. Release archives were not built in this check.
The Linux runner passed the same eleven-package build with
`--features linux` and all five Linux tests of
`cargo test --locked -p div-cli --bin div icon::`.

## Linux archive

The workflow used to run `strip` on the build outputs. Now
`tools/release/package_demos.py pack --system linux` checks those outputs,
strips temporary copies and checks the copies before archiving them.
The workflow checks the unpacked programs with `readelf` for a remaining
static symbol table. Licence collection and the archive contents list
are unchanged.

The three new tests failed before the change.
`python -m unittest tools.release.test_package_demos` passed 66 tests on
Windows using small program headers and a stand-in for `strip`. These cover
the original files, the packed copies, notices, errors from `strip` and
checks before and after stripping. The Linux release pack, real symbol
table check and archive size measurement were not run here.

## The first PNG

`DIV_RENDER_PNG` draws the first window after finite effects, smooth
scrolls and finite animated images finish. The hook advances document
time in steps of 16 ms, stopping at 3,000 ms or when no finite animation
needs a frame. The engine keeps loops at their starting positions.
Ordinary callbacks run at time zero. For a finite sequence like the
dashboard charts, `Document::request_finite_animation_frame` marks each
step for the extra frames. Windowed playback and manual `HeadlessApp`
frames use the usual callback order.

The old hook left a delayed entrance unfinished and a six-second effect
at zero. A separate test caught a smooth scroll that stayed at zero.
The Linux baseline passed the existing first-frame, chart position and
Motion title tests before this change. On Windows these commands check
the new behavior and the existing animation paths.

```
cargo test --locked -p divui --features windows,async --lib --test run_document_focus --test animation_frames --test css_animations --test animated_image --test native_animation_clock --test css_animations_oracle --test native_scroll_events
cargo test --locked -p chart-dashboard -p motion --features windows
cargo test --locked -p div-engine --lib -- animation::tests image_playback::tests
```

The runs passed 266 framework tests, 29 demo tests and seven engine tests,
with two existing measurement tests ignored. With `DIV_RENDER_PNG` set to a fresh
file for each Windows debug executable, the dashboard showed all four
charts and Motion showed the heading and the message after the fade.
This was a visual check. All three test commands also passed on Linux
with the `linux` feature in place of `windows`. The full renderer census
was not run.

## Gallery overview

The gallery opens on a design review in both themes. Overview has its own
button above the alphabetical list. The original component pages keep
their order and examples. Each panel tracks its own checklist, progress,
reminder settings and notes. Leaving the page resets the example.

The first test found no progress bars on the old start page. On Windows
`cargo test --locked -p components-gallery --features windows` passed all
18 tests. The new tests cover the checklist, navigation, the reminder
switch and slider, word count, theme changes and control bounds.
`cargo check --locked -p components-gallery` also passed for the
standalone headless exporter.

To render the six views, set `DIV_GALLERY_PICTURES` to an existing folder
and run the gallery tests with the filter `overview_fits_the_window`.
I inspected Both, Light and Dark at 900 × 640 and 1280 × 800. In the
first single-theme renders the notes stopped short of the checklist.
The writing area now fills that space. In the side-by-side views the
three cards stack within each panel.

## Sources

Original work. Windows console, standard handle and message box APIs through
the existing `windows-sys` dependency.
The demo build uses the repository's `brand/icon/app-icon-512.png` and
the CLI's existing icon code, with original code for the Win32 resource
file and VERSIONINFO formats. Build and test dependencies `png`, `toml`
and `windows-sys` were already in the lockfile.
The PNG tests use the existing `animated-image-v1` fixtures, including
the recorded last frame of `once.gif`.
The gallery overview uses the existing controls, icons and fonts in
`div-components`. It adds no assets or dependencies.
