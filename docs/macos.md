# Div on macOS

Div has no windows on macOS yet. This page says what there is, how to try it,
and what is missing. The order of the remaining work is in
[the plan](progress/2026-12-26-macos-plan.md).

**Status, 27 December 2026:** the code for a Mac without windows is written, and
the compiler accepts it for `aarch64-apple-darwin`. It has not been linked or run
on a Mac. Treat everything below as untested until the first green run of the
[macOS workflow](CI.md#macos).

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

The feature `desktop` opens no window on a Mac. An app that names it, and
`dialog`, `menu` or `http`, compiles all the same: `App::run` returns
`Error::PlatformUnavailable`, and with `DIV_RENDER_PNG=picture.png` in the
environment the app draws its first frame into that file instead. The app's own
UI tests need no window, so they are written and run as on the other systems.

These calls to the system need no window and are written for macOS:

| Call | On macOS |
|---|---|
| `paths::of`, `paths::current` | `data` and `config` in `~/Library/Application Support/<id>`, `cache` is `~/Library/Caches/<id>` |
| `shell::open_url`, `shell::reveal` | `/usr/bin/open`, and `open -R` for a file |
| `system_time_zone` | `TZ`, then `/etc/localtime` |
| today's date in a date picker | `/etc/localtime` alone, as on Linux: `TZ` does not change it |
| `dialog` | the code compiles and a test can answer it; outside a test the result is `Error::PlatformUnavailable` |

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
`xcode-select` has chosen, and says that there are no windows yet and that
nothing has run on a Mac. A Rust for Intel Macs is an error there. `div build`
makes a folder with the program, its assets and the notices, not an `.app`, and
warns that the app's icon is not used.

## Text

CoreText, the text system of macOS, reads and draws every font, those that come
with an app too. Text is gray, without colored edges, and is not hinted.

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

- Windows, native menus, the system's clipboard, file dialogs, notifications of
  changed system settings, and packaging as an `.app`.
- Any comparison with Chrome on macOS. Div's reference is Chrome 147, and Chrome
  draws text differently on each system. Until Chrome on macOS is recorded, a
  picture made on a Mac can differ from it in text widths, line heights, the
  weight of glyphs, the fonts in the table above and the look of form controls.
- Keyboard shortcuts of the Mac: editing uses Ctrl, not Command.
- Intel Macs.
