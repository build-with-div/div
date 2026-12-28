# macOS: the plan, and its first step (26 December 2026)

Div opens windows on Windows and Linux. This record says what each
system-dependent place needs on macOS, in which order, and what the first step
changed. The target is `aarch64-apple-darwin`; Intel Macs are not planned.

**Nothing here has run on a Mac.** The first step was written on Windows and
Linux. The compiler has checked it for the real target, tests included ("Verify"
says how), which finds missing modules and wrong types. It does not link, does
not compile Skia for macOS, and says nothing about pixels. The workflow at the
end is the first real check.

Sizes: **S** under 150 lines, **M** 150 to 600, **L** more.

## The font route: CoreText reads the bundled fonts

Two questions were open: which fonts tests use on macOS, and what draws them.

- **Tests use the bundled fonts**, as on the other systems
  (`FontCollection::deterministic_test`), so the text has the same faces
  everywhere. Apps use the installed fonts (`FontCollection::system`).
- **CoreText reads and draws both.** The pinned rust-skia (`a31b86b`) builds
  Skia for macOS without FreeType: `uses_freetype()` is false in
  `skia-bindings/build_support/platform/macos.rs`, the feature
  `freetype-woff2` is dropped with a warning, and Skia's system font manager
  is the CoreText one. Div decodes WOFF and WOFF2 itself, so web fonts need
  nothing more.

Two alternatives were left out:

- *FreeType on macOS* needs a changed rust-skia, kept by us. It would repeat
  Linux's pixels on a Mac.
- *Div's own outlines for all text* (`web_font_outlines.rs`, which reproduces
  Linux's web fonts) works on any system, and has the same drawback. It stays a
  way out if some text cannot be made exact with CoreText.

The cost: CoreText's advances and glyph pixels differ from the FreeType and
DirectWrite ones, so the Linux and Windows recordings do not say what is right
on macOS. That needs recordings of Chromium 147.0.7727.50 on macOS (step 3).

## Order of work

| Step | What | Size | Needs |
|---|---|---|---|
| 1 | Crates without windows: build, tests, workflow (this change) | S | nothing |
| 2 | First run of the workflow; repair what does not compile; sort the failures | S to M | a GitHub macOS runner |
| 3 | Record Chromium on macOS; text raster, metrics, generic families, form controls | L | the runner, and permission to fetch Chrome for Testing there |
| 4 | A window: event loop, software frames, pointer, wheel, keys, accessibility | L | a Mac to look at it |
| 5 | Mac keyboard and menus: Command, Option, the menu bar | M | step 4 |
| 6 | The system around the app: clipboard, dialogs, links, folders, preferences | M | step 4 |
| 7 | `div build` makes an `.app`; signing; the C library | M | an Apple developer account for signing |
| 8 | The workflow becomes a required check | S | steps 2 and 3 |

Step 3 can run beside steps 4 to 6.

## Place by place

Steps 4 to 6 were written on 27 December 2026, all but the accent color and
popups in windows of their own: [macOS: windows, menus and
dialogs](2026-12-26-macos-windows.md). The rows below are from before.

When this was written, about 190 lines in `crates/*/src` and 130 in
`crates/*/tests` asked for the system; 108 of the first were in `div-platform`.
In a further 87 lines `divui` asked for a feature together with its system.
"Falls to Linux" means that the code asks for Windows and treats every other
system as Linux.

### Crates without windows

| Place | On macOS now | Needed | Step, size |
|---|---|---|---|
| `div-geometry/src/raster.rs`, `RasterConfiguration::chromium` | **done:** `macos_grayscale` | gamma, contrast and smoothing from recordings | 3, S |
| `div-text/src/font/platform.rs`, `GlyphRasterizer` | **done:** `CoreText`, so repairs for FreeType's masks stay off | metrics rounding from recordings | 3, M |
| `div-text/src/font/collection.rs`, generic families | **done:** `macos_generics.rs`, Div's own choice | Chromium's families from recordings; the system's interface font for `system-ui`, which has no public name | 3, S |
| `div-text/src/lib.rs`, Skia's start in test programs | had a macOS section already | nothing | - |
| `div-canvas/src/context.rs`, `context/text_methods.rs` | **done:** follows the two rows at the top | recordings of canvas text | 3, S |
| `div-canvas/src/text.rs`, `geometricPrecision` | **done:** keeps the platform's raster, as on Windows; the measurement is Linux's | recordings | 3, S |
| `div-engine/src/control_geometry/text_control_natural_size.rs`, the width of a text field | Linux's rule, the font's average character width | recordings of text fields | 3, S |
| `div-dom/src/date_field.rs`, text between date and time | falls to Linux | recordings of date fields | 3, S |
| `div-paint/src/painter.rs`, grays of a `groove` border | falls to Linux | recordings | 3, S |
| `div-cli/src/skia.rs`, Skia's options | **done:** `MACOS_GN_ARGS`, without `-msse3` | text gamma and contrast from recordings | 3, S |
| Skia's pixel code on ARM | uses other vector instructions than on x86 | compare gradients, blurs and blend modes; differences of one level are possible | 3, M |

### `divui` without a window

| Place | On macOS now | Needed | Step, size |
|---|---|---|---|
| `dialog.rs`, `testing.rs` | **done:** the module is there on every system. Before, an app that used the feature `dialog` did not compile, `div new`'s default template among them | the dialog itself | 6, M |
| `paths.rs`, `shell.rs` | **done:** folders, links, showing a file and the time zone need no window; a headless test keeps the links it would open | a run on a Mac | 2, S |
| `app.rs`, `app_spec.rs` | `run` returns `PlatformUnavailable`, with the features `linux` and `windows` too: each counts only together with its system | a window feature | 4, S |
| `image_source.rs`, `file:` paths | falls to Linux, which fits | nothing | - |
| `testing.rs`, snapshots | named after the system, `name.macos.png` | nothing | - |
| `click_count.rs`, `pointer_dispatch.rs` | falls to Linux | recordings of multiple clicks and of `contextmenu` | 3, S |
| `document.rs`, `keypress` for Delete | none, as on Windows | recordings | 3, S |
| `style_preset.rs`, form control sheet | Linux's sheet | a sheet for macOS from recordings | 3, M |
| `document.rs`, `text_editing.rs`, `keyboard.rs`, `access_key.rs` | shortcuts with Ctrl | Command for shortcuts, Option for words, Command with arrows for lines | 5, M |
| `menu.rs`, `menu_bar.rs` | labels and shortcuts of Linux | the menu bar at the top of the screen, "Quit App" with Command+Q, Mac symbols for shortcuts | 5, M |

### `div-platform`

With `linux` or `windows` on macOS the library compiles without `desktop.rs`, so
`divui` has nothing to call and reports `PlatformUnavailable`.

| Place | Needed | Step, size |
|---|---|---|
| `Cargo.toml` | a feature `macos` and a dependency section for macOS: `winit`, `softbuffer`, `raw-window-handle`, `accesskit_winit`. Their macOS parts are in `Cargo.lock` already, so the licence check covers them | 4, S |
| `lib.rs`, `divui`: `any(all(feature = "linux", target_os = "linux"), ...)` | one name for "this build has a window", set by a build script, before a third system is added in about 110 places | 4, M |
| `desktop.rs` (about 2,500 lines) | the event loop on the main thread; software frames first. OpenGL is deprecated on macOS, so Metal comes later if measurements ask for it | 4, L |
| `key_names.rs`, `wheel.rs`, `click.rs`, `text_input.rs` | key names, wheel steps and momentum, the user's double-click time and caret blinking | 4, M |
| `popup_windows.rs`, `native_window_icon.rs`, `window_icon.rs` | child windows without focus; the icon comes from the `.app`, not from the window | 4, S |
| `preferences.rs`, `system_accent_color` in `lib.rs` | dark mode, reduced motion, accent color, and changes of them | 6, S |
| `windows_clipboard.rs` and the X11 clipboard | `NSPasteboard` | 6, S |
| `dialog.rs` | `NSOpenPanel` and `NSSavePanel`; today it answers `Unavailable` | 6, M |
| `shell.rs` | **done:** `/usr/bin/open` with an argument list, no shell | - |
| `paths.rs` | **done:** `~/Library/Application Support/<id>` and `~/Library/Caches/<id>` | - |
| `time_zone.rs`, `local_clock.rs` | **done:** `/etc/localtime`, as on Linux; the zone's name follows `zoneinfo/` in another folder. The offset does not read the rule at the end of a zone file: if macOS' files leave summer time to that rule, today's date in a date picker is wrong for an hour a day in summer. Check it on a Mac | 2, S |
| `text_raster.rs`, `linux_text_raster.rs` | the system's font smoothing setting, if recordings show that Chromium follows it | 3, S |

### Tools, C library, examples

| Place | Needed | Step, size |
|---|---|---|
| `div-cli`: `doctor.rs`, `xcode.rs` | **done:** asks for Xcode's command line tools and finds libclang in them; before, it looked for Linux's `libclang.so` and called every Mac incomplete | - |
| `div-cli`: `icon.rs`, `release.rs` | an `.app` folder with `Info.plist` and an `.icns` icon; today `div build` warns that the icon is not used | 7, M |
| `tools/ffi/verify_abi.py` | `libdiv_ffi.dylib` and the exported names; today it looks for `.so` | 7, S |
| `tools/release` | a script for the macOS archive | 7, M |
| `examples/rust/*` | the new feature in 21 manifests; without window features they draw a PNG already | 4, S |

### Tests

| Tests | On macOS |
|---|---|
| marked `linux-oracle`, and files under `cfg(target_os = "linux")` | not run, as on Windows |
| `div-canvas` traces, `div-svg` corpora | pass over macOS: they have no recording for it |
| `canvas_element.rs`, `canvas_element_pixels.rs` in `div-engine`; `native_font_units`, `native_line_height`, `font_relative_units`, `inline_svg_corpus`, `pointer_events_oracle`, `date_fields_oracle` and others in `divui` | ask for Windows and compare with **Linux's** recording otherwise. Those with text can fail until step 3 records macOS |
| unit tests in `div-text`, `div-layout`, `div-paint` with numbers from FreeType | can fail; the first run shows which |

No test was ignored, loosened or skipped for macOS here. The first run is
expected to be red, and its list of failures is the work list of step 2.

## What the first step changed

- `RasterConfiguration::macos_grayscale`, and `chromium()` answers with it on
  macOS. Linux and Windows are unchanged.
- `GlyphRasterizer::CoreText`. Before, macOS counted as FreeType, which turned
  on the outlines and mask repairs made for Linux.
- `div-text/src/font/macos_generics.rs`: installed families for `serif`,
  `sans-serif` and the other generic names, with a test that asks CoreText for
  each of them on a Mac.
- `div-canvas` takes its text raster from `chromium()` and its web-font
  compensation from the rasterizer in use, not from "not Windows".
- Skia's options for macOS. `-msse3` is for x86 only.
- `div-platform` and `divui`: the module `dialog` on every system, folders, links
  and time zone for macOS.
- `div doctor` checks a Mac, and `div build` no longer writes a Linux desktop
  entry there.
- `.github/workflows/macos.yml`, started by hand: it builds 14 crates and their
  tests on `macos-15` with the window features, runs the tests, lists the
  failures by crate, creates an app from the default template, tests it and draws
  its first frame, draws the `hello` example, and keeps logs and pictures for 14
  days.
- `tools/ci/cargo_test_report.py` makes that list from the output of
  `cargo test`; it never changes the result.

## Verify

```bash
python -m unittest tools.ci.test_cargo_test_report
cargo test -p div-geometry -p div-cli
cargo test -p div-text --lib
cargo test -p div-canvas
gh workflow run macos.yml --ref main    # after the workflow is on main
```

The type check for the real target, on Linux without a Mac. It needs a nightly
Rust with the component `rust-src`. Skia and ring compile C++ and C, which would
need Apple's headers, so a Cargo configuration takes the place of their build
scripts. `OUT_DIR` is a folder with a copy of `skia/bindings.rs` from a Linux
build (`target/debug/build/skia-bindings-*/out/skia/`).

```toml
# macos-check.toml
[target.aarch64-apple-darwin.skia]
rustc-env = { OUT_DIR = "/path/to/folder" }
[target.aarch64-apple-darwin.ring_core_0_17_14_]
rustc-env = {}
```

```bash
cargo +nightly check -Zbuild-std --target aarch64-apple-darwin \
  --config macos-check.toml --keep-going --tests \
  -p div-geometry -p div-style -p div-dom -p div-text -p div-layout -p div-paint \
  -p div-svg -p div-canvas -p div-compositor -p div-engine -p div-macros \
  -p div-platform -p divui -p div-cli \
  --features divui/desktop,divui/dialog,divui/menu,divui/http,divui/testing
```

On 28 December 2026 it passed for these crates, `div-components`, `div-ffi` and
the 21 examples with their window features. Linux's Skia bindings stand in for
those of macOS there, so a difference between the two would not show.

Sources: original work. The facts about rust-skia are from its build scripts at
the revision pinned in `Cargo.toml` (MIT).
