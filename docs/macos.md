# Div on macOS

This page says what works, how to try it and what is missing.
Windows, menus and dialogs have
[a page of their own](macos-windows.md). The order of the remaining work is in
[the plan](progress/2026-12-26-macos-plan.md).

**Div supports macOS on Apple silicon**, beside Windows and Linux. On 1 January
2027 the whole repository was tested on an Apple M5 with macOS 26.6.2, with
real windows, and its text was compared with Chrome 147 on the same Mac. The
[record](progress/2026-12-31-macos-support.md) has the commands, the results,
the measured speed and every known difference.

- **Tested:** macOS 26.6.2. Older commits ran on hosted M1 machines:
  [`81592854`](https://github.com/build-with-div/div/actions/runs/53005339391) passed
  12,499 tests, and the
  [five-host rehearsal](https://github.com/build-with-div/div/actions/runs/53098672504)
  installed the CLI with Cargo and built all three templates. The
  [first runs](progress/2026-12-29-arm.md#second-native-runs) were on macOS 15.8.3.
- **Not tested:** other versions. An app that `div build` makes asks for macOS
  11 or later, the oldest that Rust supports on Apple silicon.
- **Apple silicon only.** Div does not run on Intel Macs and is not meant to.

## What works

Everything that works without a window on the other systems: style, layout,
text, paint, canvas, SVG, the engine, and `divui` for tests and for pictures. An
app can be mounted, clicked, typed into and drawn into a PNG:

```rust
use div::prelude::*;

let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(800.0, 600.0, 2.0)?)?;
app.mount(|| view! { <p>"Hello from a Mac"</p> })?;
app.render_png_to(0.0, "hello.png")?;
```

The feature `desktop` opens the app's windows ([Windows on
macOS](macos-windows.md)). With `DIV_RENDER_PNG=picture.png` in the environment
the app draws its first frame into that file instead. The app's own UI tests
need no window, so they are written and run as on the other systems. The
[C library](../crates/div-ffi/README.md) builds as `libdiv_ffi.dylib`, and its C
and C++ examples run.

These calls to the system need no window:

| Call | On macOS |
|---|---|
| `paths::of`, `paths::current` | `data` and `config` in `~/Library/Application Support/<id>`, `cache` is `~/Library/Caches/<id>` |
| `shell::open_url`, `shell::reveal` | `/usr/bin/open`, and `open -R` for a file |
| `system_time_zone` | `TZ`, then `/etc/localtime` |
| today's date in a date picker | `/etc/localtime` alone, as on Linux: `TZ` does not change it |
| `dialog` | a test can answer it; an app shows the system's panel |

## Try it

You need Xcode's command line tools, Rust 1.94.1, Python 3 and Ninja. Skia is
compiled from source once. The finished one for Macs is made and tried as
those for the other systems are ([The finished Skia](skia-archives.md)), and
`div` installs it once it is published. A clone of
the repository sets the two options without which nothing links; the full list
is `SKIA_GN_ARGS` in `.github/workflows/macos.yml`, and `div new` writes the
same into the `.cargo/config.toml` of a new app.

```bash
xcode-select --install
python3 -m pip install ninja==1.13.0   # its folder must be on PATH
cargo run -p hello --features macos    # opens a window
cargo test -p div-text
```

`div doctor` checks these tools and looks for libclang in the ones that
`xcode-select` has chosen. A Rust for Intel Macs is an error there.

## Give the app to others

`div build` makes an app, `dist/<name>-<version>-macos-aarch64/<Title>.app`:

- The program, its assets, the licence notices and an `Info.plist` with the
  app's id, name and version are in it.
- The icon is the PNG that `Cargo.toml` names, in each size of the system up to
  its own. An ICO file is an error there.
- `files` and `link-schemes` under `[package.metadata.div]` name the kinds of
  files and the links that the Finder and other apps open with it. The app gets
  them through [`App::on_open`](macos-windows.md#files-and-links).
- It opens from the Finder on the Mac that made it: `div build` gives it a
  signature for that Mac.
- Signing a release is up to you, as it is for any Mac app. macOS stops an app
  from elsewhere that Apple has not checked. So sign it with your Developer ID and
  [let Apple notarize it](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)
  before you give it to others.
- It runs on macOS 11 and later. `MACOSX_DEPLOYMENT_TARGET` sets another oldest
  version.

The repository's demos are such apps:

```bash
cargo run -p div-cli -- build --features macos --manifest-path examples/rust/editor/Cargo.toml
```

## Text

CoreText reads system and application fonts. Text is gray, without colored
edges, is not hinted, and has the system's font smoothing.
`-webkit-font-smoothing` works as in Chrome. The generic families are
Chrome's:

| CSS family | Font on macOS |
|---|---|
| `serif`, `ui-serif` | Times |
| `sans-serif`, `ui-sans-serif` | Helvetica |
| `monospace`, `ui-monospace` | Menlo |
| `cursive` | Apple Chancery |
| `fantasy` | Papyrus |
| `system-ui`, `ui-rounded` | San Francisco, the font of the system |
| `math` | STIX Two Math |
| `emoji` | Apple Color Emoji |

A character that none of the named fonts has is drawn in Times, and then in the
font that macOS chooses for it, as in Chrome.

The bundled bitmap-only Noto Color Emoji face does not load with CoreText. Use
Apple Color Emoji.

In tests, use the fonts that Div brings along, as on the other systems:
`FontCollection::deterministic_test()`.

## Compared with Chrome on a Mac

Chrome 147.0.7727.50 was recorded on macOS 26.6.2. Tests compare Div with these
recordings (`chromium-macos.json` and the folders `mac-*` in
`tests/fidelity/fixtures`): text in the system's fonts, its widths, line heights
and pixels, the font of each character, form controls in each accent color,
scrollbars of both kinds, selections, system colors, the keys in text and the
browser's style sheet.

The large comparison of whole pages ([Status](status.md#measured-against-chrome))
runs on Linux only. Known differences on a Mac:

- Two pixels at the corners of a list box that scrolls.
- As on every system, the small pictures in date, time and search fields are
  Div's own, and the button that clears a search field shows only while the field
  has the focus.
- At scales that no Mac window has, such as 1.25, a scrollbar is one device
  pixel wider than Chrome's.

## What is missing

- The finished Skia has to be published, and the demo programs to download are
  for Windows and Linux. Both are made by workflows that have not run for a Mac
  yet.
- Three things work in the code and need a person to confirm them: a notification
  that appears after the user has allowed it, a pinch with real fingers, and
  VoiceOver.

A document without a window, such as a test's, has the same keys and the same
scrollbars on every system. `HeadlessApp` takes Command as well as Control for a
shortcut.
