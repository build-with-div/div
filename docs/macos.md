# Div on macOS

Div has no windows on macOS yet. This page says what there is, how to try it,
and what is missing. The order of the remaining work is in
[the plan](progress/2026-12-26-macos-plan.md).

**Status, 26 December 2026:** the code for a Mac without windows is written and
has not run on a Mac. Treat everything below as untested until the first green
run of the [macOS workflow](CI.md#macos).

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

The features `desktop`, `windows` and `linux` open no window on a Mac. An app that
names them is meant to compile all the same: `App::run` then returns
`Error::PlatformUnavailable`, and with `DIV_RENDER_PNG=picture.png` in the
environment the app draws its first frame into that file instead.

## Try it

You need Xcode's command line tools, Rust 1.94.1, Python 3 and Ninja. Skia is
compiled from source once, with the options Div sets; the environment is the one
in `.github/workflows/macos.yml`, and `div new` writes the same into the
`.cargo/config.toml` of a new app.

```bash
xcode-select --install
python3 -m pip install ninja==1.13.0
cargo run -p hello          # writes hello.png
cargo test -p div-text
```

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

Div chose these fonts. They are not taken from Chrome.

In tests, use the fonts that Div brings along, as on the other systems:
`FontCollection::deterministic_test()`.

## What is missing

- Windows, menus, the clipboard, file dialogs, notifications of changed system
  settings, and packaging as an `.app`.
- Any comparison with Chrome on macOS. Div's reference is Chrome 147, and Chrome
  draws text differently on each system. Until Chrome on macOS is recorded, a
  picture made on a Mac can differ from it in text widths, line heights, the
  weight of glyphs, the fonts in the table above and the look of form controls.
- Keyboard shortcuts of the Mac: editing uses Ctrl, not Command.
- Intel Macs.
