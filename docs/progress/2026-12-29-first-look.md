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

### Repeated callback failures

One notification belongs to the outermost run, across all its windows.
The first unhandled callback panic takes that notification before starting
a separate thread for the ownerless dialog. Its message loop cannot
dispatch events on the window thread while a callback holds the engine.
The app can close without waiting for the dialog. Later reports go to
standard error, including a failure on exit. If the notification remains
available on exit, the app shows a terminal error before returning.

The new test failed before the change because callback reports bypassed
the test notification. It now holds an engine borrow during the first
panic and records the reporting thread. It checks a second callback
while the notification is open, another after dismissal, a failure on
exit and a fresh run. No test opens a system message box.

`cargo test --locked -p divui --features windows,async --lib --test app_resilience --test animation_frames --test native_scroll_events`
passed 257 tests on Windows. The same command with `--features linux,async`
passed 256 on Linux. Each run had one existing ignored test.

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
standalone headless exporter. Both commands passed on Linux too, using
`--features linux` for the tests.

In the first single-theme renders the notes stopped short of the
checklist. The writing area now fills that space.

### Meeting controls

The review team table has a menu for each role. Changing a reply updates
its badge and the attendance count. Details edits the meeting name,
location and weekly repeat setting. Schedule offers a day selector,
calendar and time buttons. The heading follows the chosen name, day and
time. Each theme keeps its own edits when switching between views.

In a single theme the table and editor sit side by side below the
checklist and notes. With both themes visible the team has its own tab
beside Details and Schedule. Putting the labels beside the fields in
this layout keeps the cards aligned when changing tabs.

The first menu test found no team table. The layout tests caught overflow
on the Details and Schedule tabs and one extra pixel below the team at
900 × 700. The tests check that the overview fits without scrolling
at 900 × 700 and 1280 × 800. The component list scrolls independently.
The original 900 × 640 bounds checks also run.

To render the views, set `DIV_GALLERY_PICTURES` to an existing folder and run
`cargo test --locked -p components-gallery --features windows tests::overview`.
I inspected Light, Dark and Both at all three sizes, the open reply menu
and calendar, and the editing and scheduling tabs. The full Windows run
of `cargo test --locked -p components-gallery --features windows` passed
all 26 tests, including the six overview tests.

## Focus and select controls

After a click on a button, link, focusable div or checkbox, a keydown
with Ctrl, Alt or Meta held leaves the focus indication alone. Shift or
an ordinary letter shows it. The new `divui` test reproduced all 12
differences in `focus-visible-matrix-v1` before the fix. The engine
test now compares all 156 cases with no exceptions.

The two focus recordings send different inputs. The matrix sets each
modifier's own flag. The `focus-options-v1` capture sends no modifier
flags, even for Control. The latter test now sends the recorded flags.
Both tests use the original expected states.

The paint test detected an arrow inside an empty native select with
`size="4"`. The painter now uses the layout engine's list box decision
for the arrow, corners and placement of the first label. The test also
checks the drop-down arrow at sizes zero and one, a multiple select and
a control with native appearance disabled.

Windows passed 52 framework integration tests, 15 keyboard and popup
unit tests, 20 focus and arrow unit tests and 34 engine integration tests.

```
cargo test --locked -p divui --features windows,async,testing --test focus_visible_keys --test focus_options --test select_list_box_paint --test select_oracle --test link_focus --test native_focus --test focus_navigation_oracle --test forms_activation_oracle --test native_control_geometry --test native_control_scales --test native_controls_oracle --test form_controls_under_change --test window_focus --test editing_host_focus --test access_key_oracle --no-fail-fast
cargo test --locked -p divui --features windows,async --lib -- keyboard:: select_keys:: native_popup::
cargo test --locked -p div-engine -p div-paint --lib -- focus_visible:: select_arrow::
cargo test --locked -p div-engine --test state_pseudo_classes --test rule_cascade --test focus_navigation
```

### Hidden list box rows

In `wpt/css_display/select-4-option-optgroup-display-none` the fourth
select has a visible group with one hidden option. Moving the first
label to the top left of a list box exposed the option's text in the
four-pixel-wide interior. The fallback painter reads the DOM directly.
It now skips a `display: none` subtree before looking for list box text.
A later visible option keeps its position. Closed drop-downs keep their
previous label behavior.

The supplied Div renders before and after the arrow change differed only
inside that box, by 56, 80, 120 and 208 pixels at 1×, 1.25×, 1.5× and 2×.
At 1× the earlier render matched Chromium exactly. At 2× the earlier
render already differed from Chromium by 24,108 pixels. Of those, 9,408
are in the heading and 12,672 in the green text above the controls. Div
wraps the heading to two lines where Chromium shows one clipped line.
The list boxes start at device y = 259 in Div and 225 in Chromium.
This separate layout difference remains open.

Both new bitmap tests failed before the fix. The reduced case compares
the hidden option with an empty group at all four scales, then reveals
the option. A second test compares a visible row with and without hidden
options and a hidden group before it. Both run with and without
`multiple`. Windows passed 45 integration tests and 10 paint tests.
The full WPT page was not rerendered.

```
cargo test --locked -p divui --features windows,async,testing --test select_list_box_paint --test select_oracle --test native_control_geometry --test native_control_scales --test native_controls_oracle --test form_controls_under_change --test element_pages --no-fail-fast
cargo test --locked -p div-paint --lib select_arrow::
```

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
`div-components`. The date button opens Div's calendar with
`Element::show_picker` on a date input. The gallery adds no assets or
dependencies.
The focus tests use the pinned Chrome 147 recordings
`focus-visible-matrix-v1` and `focus-options-v1` and their capture
scripts. The select follows the HTML Standard's rendering rules for
the select element and the existing `div_layout::browser_control::is_list_box`.
The hidden-row tests use the structure of the repository's CSS Display
fixture and its reference. The pixel counts compare the supplied Chromium
and Div captures of that fixture.
