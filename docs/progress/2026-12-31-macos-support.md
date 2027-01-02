# macOS: the whole repository on a Mac, 31 December 2026 and 1 January 2027

Everything in the repository that can run on macOS was run on one, what was
broken or missing beside Windows and Linux was repaired, and the speed was
measured. [Div on macOS](../macos.md) and [Windows on macOS](../macos-windows.md)
say what an app gets.

**Machine:** Apple M5 with 10 cores and 24 GB, macOS 26.6.2 (25G83), Command
Line Tools without Xcode, the built-in display at scale 2 and 120 Hz. Rust
1.94.1, Skia compiled from source with the flags of
`.github/workflows/macos.yml`. All numbers are of this working tree, on top of
`97b1d081`. Nothing here ran on Windows, Linux or a hosted Mac.

On 1 January the work was merged with `main` at `0e2f7de3`, and everything that needs
no window ran again on the merged tree: 14,356 tests in 627 programs, 85 of the
macro crates, 74 documentation tests, 126 of `div-cli`, 5 of `pixel-compare`, the
check of the C library's symbols, 71 Python modules and 26 checks. All passed. The
table has the numbers from before the merge.

## Results

| Check | Result |
|---|---|
| Rust tests without a window: 627 programs | 14,310 passed, 0 failed, 22 ignored |
| `div-macros`, `div-style-derive` | 82 passed, and 3 for errors at compile time |
| Window, clipboard and timing tests: 23 programs, one by one | All pass. `mac_system_input` and `mac_window_state` need an unlocked screen: they failed behind a locked one and passed when it was unlocked, with the same programs. That run left out maximizing and fullscreen, see below |
| Documentation tests | 74 passed, 0 failed, 18 ignored |
| `pixel-compare`, built alone | 5 passed |
| Python: 70 modules; 26 checks of ledgers and generated files | All pass |
| C library | 165 symbols; 41 C and 35 C++ programs; its windows open, draw and become the active one (`--require-active-window`, which needs an unlocked screen too) |
| Nine examples with a window, drawn by the processor and with Metal | All open, do their work and end |
| `div new`, `dev` and `build` with the three templates, and their snapshots | Pass; live CSS shows a saved file after 270 ms (median) |
| Miri, address and undefined-behavior sanitizers on `div-ffi` | No finding |
| `leaks` on `div-ffi` | 0 with one thread; with several, a few KB in HarfBuzz: see below |
| Fuzzing: 18 targets, 30 seconds each | 3,711,147 inputs, no finding |
| Formatting of Rust and C, style table, provenance, notices | Pass |

## What was broken

Found by running the tests and by using the examples.

| Where | What went wrong | Now |
|---|---|---|
| `div-text`, `div-geometry`: text | Text was drawn without the system's font smoothing and with another gamma than Chrome's. `system-ui` was Helvetica Neue. Lines in Helvetica, Times and Courier were not as high as Chrome's, and some weights took another face | Lines of Helvetica, Times and Menlo have Chrome's pixels in all four modes of `-webkit-font-smoothing`, at scales 1 and 2 |
| `div-text`: opening several documents | Each asked the system for the names of all fonts, which was most of the time | One font manager for the process. A font installed later is still found (`macos_later_font.rs`) |
| `div-engine`: text fields | Widths followed the rule of Windows | The rule of Chrome on macOS: the drawn width of `x` |
| `div-text`: characters that no named font has | They took any font that had them, such as Helvetica where Chrome takes Times | Chrome's font for each of 648 recorded combinations (ledger F0089, `macos_faces.rs`) |
| `div-style`, `div-dom`, `divui`: colors | Selections, system colors, focus rings and the browser's style sheet were those of Linux | Chrome's on a Mac (ledger F0084, F0085) |
| `div-style`, `div-engine`: small text | Text below 9 px that takes its size from the default was drawn smaller than Chrome's on a Mac | At least 9 px, and `em` still counts from the size asked for (F0089) |
| `div-paint`: number fields | Their arrows were those of Linux | The Mac's, with the half under the mouse and the pressed one shaded (F0085). All recorded cases fit |
| `divui`: keys in text | They followed Apple's guide. Selections, Delete on accents, and Control with O, T and Y were missing or different | What Chrome does for each key of the system's list (F0088) |
| `div-platform`: wheel | 100/3 px for a line, as on Windows | 40 px |
| `div-platform`: Dock icon without a bundle, pointer over a popup | The icon was not sharp; over a popup the pointer kept its shape | Right for a Retina display; the popup's own shapes |
| `.cargo/config.toml`, `div-cli`: oldest macOS | Apps built on macOS 26 called a function that earlier ones lack, and would not have started there | C++ and Rust are compiled for macOS 11 |
| `examples/rust/framework-test` | The click that it checks missed its button | It finds the button |
| `div-platform`: drawing a changed part | Each frame of the processor was copied as a whole. A box of 40 pixels cost 85% of a core | Tiles; only changed ones are made again: 10% |
| `div-platform`: fullscreen | A size, a title bar or another state that the app asked for while macOS animated fullscreen was lost | It waits for the end of the animation, 5 seconds at most |
| `div-platform`: maximized | A window at its largest allowed size was reported as maximized | Only one that fills its screen |
| `div-cli`: `div build` | It made a folder with a bare program, for which macOS has no icon, name or notifications | An `.app`, with a signature for this Mac |
| `div-ffi`: `libdiv_ffi.dylib` | The library named the folder it was built in, so a program could not load it from elsewhere | `@rpath/libdivui.0.dylib` |
| `tools/`: scripts for the C library, the CLI's templates, start times, formatting and collapsed tables, and three of their tests | They took things of Linux for granted, such as its shared memory folder or the unit of a process's peak memory | They run on macOS too |

These hold on every system:

- **Selected text** (`crates/div-paint/src/selection_painter.rs`). Of a text that
  is selected in part, only what lies in the highlight takes the selection's
  color; letters that stand out of it keep theirs, as in Chrome's recordings
  (`letters_out_of_the_highlight` in `text_selection_oracle.rs`).
- **Date fields** (`crates/div-engine/src/date_fields.rs`). The year that a field
  fills in is the one of the computer's time zone, not of UTC.
- **Font sizes** (`crates/div-style/src/font_size_keywords.rs`). A `calc()` that is
  not a percentage alone is an absolute size, so `monospace` does not shrink it
  (F0089).
- **List boxes** (`crates/div-paint/src/painter.rs`). The focus ring lies over the
  options and the scrollbar. Linux's recording of the same control fits it too.
- **Scrollbars and grips** (`crates/div-paint/src/scroll_bar_parts.rs`,
  `resizer.rs`). The place of the thumb in a box that runs from right to left, and
  the grip of a resizable box at scales above 1. Its lines and their distance from
  the edges are one CSS pixel, rounded up to whole device pixels, and its light
  lines lie over its dark ones. Chrome's grips at 110%, 125%, 150% and 175% are
  recorded on this Mac (`capture_mac_scrollbars_oracle.py --grips`), and
  `the_grip_has_the_recorded_pixels_at_fractional_scales` compares every pixel.
  There, the bars of macOS are cut to whole device pixels and those of Windows and
  Linux rounded.
- **Page keys** (`crates/div-engine/src/text_caret.rs`). A page that reaches the
  first or last line of a text area goes to the edge of its text.

## What was missing

| Part | Windows and Linux had | macOS had | Now on macOS |
|---|---|---|---|
| Drawing on the graphics card | Vulkan | nothing | Metal, chosen by the same measure; `DIV_RENDERER=metal` or `processor` |
| Tray icon | yes | nothing | The menu bar |
| Notifications | yes | nothing | Notification Center, for an app with a bundle |
| Popups that leave their window | yes | inside the window | Windows of their own that take no focus |
| Inserted text | yes | keys only | The emoji picker and dictation reach the focused field |
| Pinch on a trackpad | as a `wheel` event | nothing | the same |
| Access keys | Alt | nothing | Control and Option |
| Scrolling to the start or end of a page | Control with Home and End | Home and End | also Command with Up and Down |
| Saying no to a logout | yes | macOS waited until it gave up | The app answers |
| Files and links opened with the app | as arguments of a new start | nothing | `App::on_open`, and `files` and `link-schemes` in `Cargo.toml` |
| The user's accent color | Windows | nothing | followed while the app runs, with the highlight color and the caret's time (F0086) |
| The user's kind of scrollbars | | bars that always take room | also those that lie over the page (F0087) |
| The demos as apps | archives | nothing | `div build` makes an app of each |
| A finished Skia | yes | nothing | made, installed and tried here; see below |

## Speed

Release build, window of 1280 × 800 points at scale 2, display at 120 Hz, five
seconds each after the first (`window_frames`). "Processor" is the time of all
threads, in percent of one core. Measured on an unlocked screen on 1 January,
after the last changes.

| Page | Drawn by | Frames a second | Gap p95, ms | Processor |
|---|---|---:|---:|---:|
| 100 turning boxes | processor | 120.0 | 8.39 | 51.3% |
| 100 turning boxes | Metal | 120.2 | 9.84 | 55.7% |
| A list of 2,000 rows that scrolls | processor | 120.0 | 8.48 | 57.2% |
| A list of 2,000 rows that scrolls | Metal | 120.0 | 8.66 | 49.0% |
| One box of 40 pixels that changes | processor | 120.0 | 8.55 | 7.8% |
| One box of 40 pixels that changes | Metal | 120.0 | 8.50 | 14.4% |
| A page on which nothing happens | both | 0 | | 0.0% |

Before the tiles the processor reached 108 and 107 frames for the first two
pages with a whole core, and took 85% for the third.

A page of 10,000 nodes (`window_costs`), beside the
[Windows record](2026-12-27-start-draw-idle.md) of 27 December. That was another
processor and an older commit, so the columns show that macOS is not slower,
and not by how much the systems differ.

| | Windows, 27 December | This Mac |
|---|---:|---:|
| First frame | 719 ms | 95 ms |
| One text change | 25 ms | 1.7 ms |
| One frame of scrolling | 13 ms | 1.1 ms |
| Pointer to the next row, with a hover style | 3.7 ms | 0.47 ms |
| Wake-ups of a still page in a minute | 0 | 0 |
| Memory with the page | 155 MB | 94 MB |
| `hello`, start to first picture; peak memory | 120 ms; 21 MB | 28 ms; 29 MB |
| Components gallery, the same | 260 ms; 38 MB | 93 ms; 54 MB |

After the last scroll a page needs frames for 0.8 seconds more, until the scroll
bar that lies over it has faded. Then it is still. The first start of a program
after a build takes half a second more, in which macOS checks the new file.

`v02_perf` meets every threshold of `v02-reference-profile.json` that it reads:
p95 from input to present 0.08 ms (at most 33.3), 944 frames a second with 100
animations (at least 60), 0.1% more memory after 10,000 interactions (at most
2%), no work for an unchanged page and no object left. That profile asks for
Linux machines, so this qualifies nothing.

An open window at rest uses no processor time. Its memory, as `footprint`
counts it, is 31 MB for `hello` and 64 MB for the gallery with the processor, 56
and 120 MB with Metal. An app starts with the first and takes the second only
when drawing is worth it.

## Known differences and what was not tested

| Subsystem | What remains |
|---|---|
| `div-paint` | Two pixels at the corners of a list box that scrolls |
| `div-cli` | The finished Skia for Macs has no address yet: the workflow that makes it has to run and its files have to be published |
| Found here, the same on every system, not repaired | A line outside of a clamped block does not grow for a ruby annotation (18 px, in Chrome 27 px; [issue 283](https://github.com/build-with-div/div/issues/283)). Chrome paints an outline over the content of its box but under positioned children; Div differs in 39 of 60 cases tried ([issue 284](https://github.com/build-with-div/div/issues/284)). The button that clears a search field shows only with the focus, in Chrome also under the mouse ([issue 285](https://github.com/build-with-div/div/issues/285)) |
| The census, coverage gates and `pixel-compare` runs | They compare with Chrome on Linux and do not run on this Mac. The [paired comparison](https://github.com/build-with-div/div/actions/runs/53253586947) of `b9b53690` with the lines of the grip rounded up (`d01e8ac3`, [issue 282](https://github.com/build-with-div/div/issues/282)) changed 15 of 28,224 frames: 11 became exact, none lost that and none moved further from Chrome. It is diagnostic and does not qualify the renderer. Without that rounding five frames at 125% had moved further away. The grip's drawing order was repaired after it; in the style of Windows and Linux that changes no pixel at 100%, 125%, 150%, 175% and 200%. [Issue 280](https://github.com/build-with-div/div/issues/280) and, for the Vulkan code that moved, [issue 281](https://github.com/build-with-div/div/issues/281) hold the checks on Windows and Linux |
| Not seen by a person | A notification after the user has allowed it; a pinch with real fingers; VoiceOver |
| Maximizing and fullscreen | `mac_window_state` takes the whole screen for them, so only with `DIV_WINDOW_STATE=all`. They passed here on 1 January, and on GitHub's Mac on 2 January with all changes |
| Other Macs | One machine with macOS 26.6.2, and GitHub's virtual one with 26.7.3, which has no graphics card: Metal was seen on the M5 only |
| PingFang | macOS downloads the version in the recordings of Chrome (`PingFang.ttc`, 21.0d1e1). A Mac without it, as GitHub's, has `PingFangUI.ttc` (21.4d1e1), whose characters have other widths. 16 of the 688 fonts in `mac_text_oracle` and a case of `text_details_oracle` are not compared there. How Chrome measures text with that version was not recorded |
| `check_dependency_licences.py` for `site/showcase` | 23 crates of its lock file were not on this machine and not fetched |
| The leak sanitizer | Does not exist for this target. `leaks` checked `div-ffi`'s tests instead |
| HarfBuzz | When two threads use one of Apple's fonts for the first time at the same moment, both prepare its tables (`hb_aat_layout_chain_accelerator_t`) and the sets of one copy are not freed. 30 threads one after the other left nothing; 15 pairs left 1,760 bytes, and none once the font was in use. An app lays out text on one thread |

The dependency audit first failed here with RUSTSEC-2026-0752 in `zbus` 5.19.2.
This work now has 5.19.3 from `main`, which repairs it.

## Apps for the Finder and the finished Skia

`div build` made an app of each of the 28 programs in `examples/rust`, with its own
name, id and icon, a valid signature for this Mac, and macOS 11 as the oldest
version in the program and in its `Info.plist`. macOS opened 27 of them through
its launch service, as the Finder does; each showed its window and drew its first
frame. `framework-test` checks a click on the command line and has no window
unless it is asked for; it passes. `package_demos.py` packed the eleven programs of
the release into an archive marked as a test, and each drew its first frame from
the unpacked one. The licence texts of the `objc2` and `dispatch` crates, whose packages
come without them, are in `licensing/package-texts.toml`. Ten of those entries wait
for the project owner, and until then only an archive marked as a test can be
packed: `objc2`'s own licence file says that it is unclear from Xcode's licence
whether works derived from Apple's SDKs may be distributed.

`tools/release/skia_archives.py` made an archive for `aarch64-apple-darwin`
(9.8 MB, for macOS 11 and later). A project of `div new` installed it, with Ninja
and clang out of reach. Its first start, with the build, took 71 seconds and its
release build 51, and it drew its page.

## Commands

```bash
# The flags of Skia are SKIA_GN_ARGS in .github/workflows/macos.yml.
cargo test --workspace --exclude pixel-compare \
  --features divui/desktop,divui/dialog,divui/menu,divui/notification,divui/tray,divui/http,divui/websocket,divui/testing,divui/live-css,divui/drawing-bench,div-ffi/macos
cargo test -p pixel-compare                     # alone: its compiler needs over 11 GiB
# Takes the whole screen for a few seconds.
DIV_WINDOW_STATE=all cargo test -p div-platform --features macos --test mac_window_state
python3 tools/qualification/capture_mac_text_oracle.py --help
python3 tools/ffi/verify_abi.py
python3 tools/ffi/verify_native_window.py --protocol cocoa --require-active-window
cargo run --release -p divui --features macos,async --example window_frames -- boxes 5 1280 800
cargo run --release -p divui --features macos --example window_costs
cargo run --release -p div-engine --example v02_perf
python3 tools/performance/start_times.py target/release/hello target/release/components-gallery
```

## Sources

Original work, Apple's public documentation and headers through the `objc2`
crates, and facts observed by running the pinned Chrome 147.0.7727.50 on macOS
(ledger F0084 to F0089, and additions to two older facts). That a slow notch of a
wheel gives 4 px, a tenth of a line, is from public reports of Chrome's events
([one](https://github.com/go-gui-org/go-gui/pull/1390),
[another](https://github.com/osmandapp/web/pull/2050)), not from a recording. No upstream source
was read. New direct dependencies, in builds for macOS only: `objc2-io-surface`
in `div-platform`, and `objc2`, `objc2-core-foundation` and
`objc2-core-graphics` in `div-compositor`. All are under allowed licences and
were in `Cargo.lock` already ([review](../v02/dependency-review.md)).
