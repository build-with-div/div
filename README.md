# Div

Desktop apps in Rust, styled with CSS and checked against Chrome.

Div is a UI framework. You write elements with HTML's names in Rust and style
them with CSS. There is no HTML file, no JavaScript and no browser in your app:
Div does the layout and the drawing itself, with the Skia graphics library.
Whole pages are compared with Chrome for Testing 147.0.7727.50, pixel by pixel,
so a design made for the web can be carried over and checked.

Div is an alpha: [0.1.0-alpha.1](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1)
is its first version, and the API will change. Apps run on Windows and on Linux
(X11; on Wayland through XWayland). There is no macOS version yet.
[Status](docs/status.md) says what works, what is measured and what is missing,
and [Is Div for me?](site/src/content/docs/docs/is-div-for-me.md) when to take
it, when not, and how it differs from other Rust UI frameworks.

<picture><source media="(prefers-reduced-motion: reduce)" srcset="site/src/assets/showcase/demo-chart-dashboard.png"><img src="site/src/assets/showcase/demo-chart-dashboard.webp" alt="The chart dashboard in its dark theme, with area, bar, line and ring charts. The mouse moves over a chart and a small box shows the values of each day, the year changes from 2025 to 2026, and the bars of the sales chart go from stacked to grouped"></picture>

<p>
<picture><source media="(prefers-reduced-motion: reduce)" srcset="site/src/assets/showcase/demo-components-gallery.png"><img src="site/src/assets/showcase/demo-components-gallery.webp" width="49%" alt="The components gallery in its dark theme: a command palette opens and finds 'Billing' while 'bil' is typed, then a dialog with two text fields opens and closes"></picture>
<picture><source media="(prefers-reduced-motion: reduce)" srcset="site/src/assets/showcase/demo-signup.png"><img src="site/src/assets/showcase/demo-signup.webp" width="49%" alt="The sign-up form: 'Create account' on the empty form marks the fields in red with a message at each, the messages go away as the fields are filled in, and at the end an answer says that the account was created"></picture>
</p>

Three of the demo programs in use: `chart-dashboard`, `components-gallery` and
`signup`. Div drew every frame, without a window; only the mouse pointer was
added afterwards. The figures are made up.

A whole app, in one file:

```rust,no_run
use div::prelude::*;

fn main() -> Result<(), Error> {
    let count = create_signal(0_i32);
    let app = App::builder()
        .title("Div")
        .size(LogicalSize::new(800.0, 600.0))
        .build()?;

    app.run(move || view! {
        <button
            style:padding="8px 16px"
            on:click={move |_| count.update(|value| *value += 1)}
        >
            {count.get()}
        </button>
    })
}
```

## Look at it first

The [first release](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1)
has eleven demo programs for Windows and Linux. Unpack the archive and start one;
nothing is installed. [Demos](docs/demos.md) says what each one shows.

<picture><source media="(prefers-reduced-motion: reduce)" srcset="site/src/assets/showcase/demo-markdown.png"><img src="site/src/assets/showcase/demo-markdown.webp" alt="The Markdown editor: text typed on the left shows at once on the finished page on the right, a task is ticked, the page scrolls to a table and to coloured code, and the window changes to the dark theme"></picture>

This one is `markdown`, an editor with the finished page beside the text.

## Good to know before you start

- **The processor does the drawing.** OpenGL only puts the finished picture on
  the screen, and Div does without it where it is missing. Div is not made for
  very large scenes that move all the time.
- **Long lists of styled components are slow** to build and to scroll. Give
  elements only to the rows in view, as the log viewer demo does.
- **Text fields have no right-click menu yet.** Ctrl+C, Ctrl+X, Ctrl+V and
  Ctrl+Z work.
- **The components differ from Chrome in places.** Nine simple ones at rest match
  shadcn/ui in 251 of 336 pictures, components in use in 654 of 920, and ten with
  a popup, such as a menu or a dialog, in 72 of 160. All 72 show the popup
  closed; no open one matches yet
  ([numbers](docs/status.md#measured-against-chrome)).
- **Screen readers:** names, roles and states reach Windows and Linux and are
  tested, but nobody has recorded a session with a real screen reader yet.

## Start an app

Nothing of Div is on crates.io yet, so `cargo add` cannot fetch it. The `div`
command, built from this repository, makes a project with the right
dependencies.

You need a PC with a 64-bit x86 processor, about 15 GB of free disk space, Rust
1.85 or newer, Git, Python 3, Ninja and clang, and on Windows the Visual Studio
C++ build tools.
[Getting started](site/src/content/docs/docs/getting-started.md) says how to
install them on each system.

```bash
cargo install --locked --git https://github.com/build-with-div/div --tag v0.1.0-alpha.1 div-cli
div doctor      # names what is missing and how to get it
div new my-app
cd my-app
div dev         # opens the app; builds it again when you save a file
```

The app keeps the version of Div that your `div` command has, whatever changes
here later. Installing downloads about 850 MB (2 GB on disk), mostly the sources
of the Skia graphics library, and warns about patches `not used in the crate
graph`; that is expected. The first `div dev` compiles Skia. For the smallest template
that took 8 to 16 minutes on CI machines. In your code the package `divui` is
called `div`: `use div::prelude::*`.

No screen, as over SSH or in a container? `DIV_RENDER_PNG=first-frame.png cargo run`
draws the app's first frame into a picture instead of opening a window.
[Without a screen](site/src/content/docs/docs/getting-started.md#without-a-screen)
has the line for PowerShell.

## Run the examples

They need the same tools, and a copy of this repository. The first one compiles
Skia again, for this copy:

```bash
git clone --branch v0.1.0-alpha.1 https://github.com/build-with-div/div
cd div
cargo run --locked --package hello                    # no window: writes hello.png
cargo run --locked --package hello --features windows # a window on Windows
cargo run --locked --package hello --features linux   # a window on Linux
```

[The demos](docs/demos.md) are larger, and start the same way. To change Div
itself, read [the development guide](docs/DEVELOPMENT.md); it has the settings
that the tests need.

## Learn Div

The documentation website is not public yet. Until it is, read its pages here:

1. [Getting started](site/src/content/docs/docs/getting-started.md): install
   the tools, make an app, change, test and build it.
2. [Tutorial](site/src/content/docs/docs/tutorial.mdx): a notes app. Its code
   is [`examples/guides/notes.rs`](examples/guides/notes.rs).
3. Concepts: [views](site/src/content/docs/docs/concepts/views.mdx),
   [elements](site/src/content/docs/docs/concepts/elements.mdx),
   [styling](site/src/content/docs/docs/concepts/styling.mdx),
   [layout](site/src/content/docs/docs/concepts/layout.mdx),
   [events and state](site/src/content/docs/docs/concepts/events-and-state.mdx),
   [apps and windows](site/src/content/docs/docs/concepts/windows.mdx). Their
   code is in [`site/showcase/src/docs`](site/showcase/src/docs) and
   [`snippets`](site/showcase/src/snippets).
4. [Guides](site/src/content/docs/docs/guides) for one task each, and a
   [cookbook](site/src/content/docs/docs/cookbook.mdx). Their code is in
   [`examples/guides`](examples/guides).
5. [The `div` command](site/src/content/docs/docs/services/cli.mdx),
   [testing](site/src/content/docs/docs/services/testing.mdx) and
   [troubleshooting](site/src/content/docs/docs/troubleshooting.mdx).

On GitHub these pages do not show the code they include, so open the named
files beside them, and their links to other pages lead nowhere: come back to
this list. For the Rust interface, run `cargo doc --open` in your app.

From C or C++, start with [the C ABI](crates/div-ffi/README.md#quick-start).

## Repository

| Path | Contents |
| --- | --- |
| `crates/divui` | The application framework (`use div::prelude::*`) |
| `crates/div-engine`, `div-style`, `div-layout`, `div-text`, `div-paint`, `div-compositor` | The rendering engine |
| `crates/div-platform` | Windows and X11 integration |
| `crates/div-macros`, `div-cli`, `div-components` | `view!`, the `div` command, shadcn/ui components |
| `crates/div-ffi`, `include/` | The C ABI (`divui_*`) and its generated headers |
| `examples/rust`, `examples/c` | Rust apps and C/C++ ABI consumers |
| `tests/fidelity` | The Chromium comparison harness, WPT ports and component reference |
| `tools` | Generators, qualification, release and migration tooling |
| `docs` | Contributor documentation, RFCs and the renderer contract |

The comparison evidence (census results, the frozen 5,731-image archive and
older receipts) lives in
[build-with-div/div-fidelity-data](https://github.com/build-with-div/div-fidelity-data),
pinned by `fidelity-data.lock`. `python3 tools/fidelity_data.py fetch`
restores the part the gates read.

This repository was imported from Open UI, an archived repository where the
earlier history, the retired C++/Blink backend and the progress logs remain.

## More documentation

- [Status](docs/status.md) and [changelog](CHANGELOG.md)
- [Components](crates/div-components/README.md)
- [Development](docs/DEVELOPMENT.md) and [CI](docs/CI.md)
- [Contributing](CONTRIBUTING.md) and [reporting a security problem](SECURITY.md)
- [Rendering pipeline](docs/architecture/rendering-pipeline-overview.md)
- [Renderer contract](docs/renderer/contract.md)
- [C ABI](crates/div-ffi/README.md)
- [What comes next](site/src/content/docs/docs/roadmap.md)
- [RFCs](docs/alpha/rfcs) and the [plan](docs/alpha/plan.md) for the first alpha

## Licence

Div is licensed under [Apache-2.0](LICENSE). Parts of its layout, style, text
and drawing code are ported from Chromium and other projects under their own
permissive licences. [NOTICE](NOTICE) names every ported file with its source,
and [LICENSING.md](LICENSING.md) has the rules. `div build` puts the notices next
to your app.
