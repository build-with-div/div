# Div on macOS

This page says what works, how to try it and what is missing.
Windows, menus and dialogs have
[a page of their own](macos-windows.md). The order of the remaining work is in
[the plan](progress/2026-12-26-macos-plan.md).

**Apple Silicon is an alpha target. Desktop integration remains experimental.**
The [hosted M1 rerun at `81592854`](https://github.com/build-with-div/div/actions/runs/53005339391)
passed 12,499 tests, with 38 ignored and no failures. The
[five-host rehearsal](https://github.com/build-with-div/div/actions/runs/53098672504)
also installed the CLI with Cargo and built all three templates on Apple Silicon.
Before release, check real windows, text input, clipboard, display scaling,
menus, dialogs, reopening the app and its packaged build on a MacBook.
A Linux browser comparison cannot establish rendering parity on macOS.

### Earlier runs

On 29 December 2026 the
[macOS workflow](CI.md#macos) ran on a virtual Apple M1 with macOS 15.8.3.
The framework suite passed 12,305 tests and failed 84. The default app
passed another four tests and drew its first frame. The `hello` example
wrote a PNG. Two windows presented frames, the event loop woke up and
the clipboard round-tripped Unicode text. See the
[results and follow-up](progress/2026-12-29-arm.md#second-native-runs).

On 31 December [main at 74f9f146](https://github.com/build-with-div/div/actions/runs/52980399121)
passed 12,495 tests, failed four and ignored 38 on macOS 15.8.3.
The default app and the hello example both rendered. The
[Mac fidelity checks](progress/2026-12-31-mac-fidelity.md) describe
the four differences and how the tests changed.

## What is meant to work

The crates that open no window, on Apple silicon (`aarch64-apple-darwin`): style,
layout, text, paint, canvas, SVG, the engine, and `divui` for tests and for
pictures. An app can be mounted, clicked, typed into and drawn into a PNG:

```rust
use div::prelude::*;

let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(800.0, 600.0, 2.0)?)?;
app.mount(|| view! { <p>"Hello from a Mac"</p> })?;
app.render_png_to(0.0, "hello.png")?;
```

The feature `desktop` opens the app's windows ([Windows on
macOS](macos-windows.md)). With `DIV_RENDER_PNG=picture.png` in the environment
the app draws its first frame into that file instead. The app's own UI tests
need no window, so they are written and run as on the other systems.

These calls to the system need no window and are written for macOS:

| Call | On macOS |
|---|---|
| `paths::of`, `paths::current` | `data` and `config` in `~/Library/Application Support/<id>`, `cache` is `~/Library/Caches/<id>` |
| `shell::open_url`, `shell::reveal` | `/usr/bin/open`, and `open -R` for a file |
| `system_time_zone` | `TZ`, then `/etc/localtime` |
| today's date in a date picker | `/etc/localtime` alone, as on Linux: `TZ` does not change it |
| `dialog` | a test can answer it; an app shows the system's panel |

## Try it

You need Xcode's command line tools, Rust 1.94.1, Python 3 and Ninja. Skia is
compiled from source once. A clone of the repository sets the two options
without which nothing links; the full list is `SKIA_GN_ARGS` in
`.github/workflows/macos.yml`, and `div new` writes the same into the
`.cargo/config.toml` of a new app.

```bash
xcode-select --install
python3 -m pip install ninja==1.13.0   # its folder must be on PATH
cargo run -p hello          # writes hello.png
cargo test -p div-text
```

`div doctor` checks these tools, looks for libclang in the ones that
`xcode-select` has chosen, and warns that windows are experimental. A Rust
for Intel Macs is an error there. `div build`
makes a folder with the program, its assets and the notices, not an `.app`, and
warns that the app's icon is not used.

## Text

CoreText reads system and application fonts. The bundled bitmap-only
Noto Color Emoji face does not load there. Use Apple Color Emoji. Text is gray, without colored edges, and is not hinted.

| CSS family | Font on macOS |
|---|---|
| `serif`, `ui-serif` | Times |
| `sans-serif`, `ui-sans-serif` | Helvetica |
| `monospace`, `ui-monospace` | Menlo |
| `cursive` | Apple Chancery |
| `fantasy` | Papyrus |
| `system-ui`, `ui-rounded` | Helvetica Neue |
| `math` | STIX Two Math |
| `emoji` | Apple Color Emoji |

These are Div's own choice. Which fonts Chrome uses on macOS is not recorded yet.

In tests, use the fonts that Div brings along, as on the other systems:
`FontCollection::deterministic_test()`.

## What is missing

- A green framework run on a Mac and packaging as an `.app`.
- What [Windows on macOS](macos-windows.md#what-is-missing) lists.
- Any comparison with Chrome on macOS. Div's reference is Chrome 147, and Chrome
  draws text differently on each system. Until Chrome on macOS is recorded, a
  picture made on a Mac can differ from it in text widths, line heights, the
  weight of glyphs, the fonts in the table above and the look of form controls.
- The keys of the Mac in a document without a window: `HeadlessApp` has the same
  keys on every system. It takes Command as well as Ctrl for a shortcut.
- Intel Macs.
