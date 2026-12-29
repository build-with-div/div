# Div

Everything you love about web UI, none of the weight.

Div is a native Rust UI framework for desktop apps. It lays out and paints
CSS-styled views with Skia: no HTML, no JavaScript, no webview. Its renderer
is measured pixel by pixel against Chrome for Testing 147.0.7727.50, so
designs built for the web can be ported and checked.

Div is an alpha: [0.1.0-alpha.1](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1)
is its first version, and the API will change. Apps run on Windows and on Linux
(X11; on Wayland through XWayland). There is no macOS version yet.
[Status](docs/status.md) says what works, what is measured and what is missing.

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

## Start an app

Nothing of Div is on crates.io yet, so `cargo add` cannot fetch it. The `div`
command, built from this repository, makes a project with the right
dependencies.

You need a PC with a 64-bit x86 processor, about 8 GB of free disk space, Rust
1.85 or newer, Git, and C++ build tools: on Windows Visual Studio's, on Linux
some packages.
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
graph`; that is expected. `div` then downloads a finished Skia if one fits your
system. If none does, `div doctor` says why, and the first `div dev` compiles Skia:
that takes Python 3, Ninja, clang and 15 GB of disk space, and for the smallest
template it took 8 to 16 minutes on CI machines. In your code the package `divui`
is called `div`: `use div::prelude::*`.

No screen, as over SSH or in a container? `DIV_RENDER_PNG=first-frame.png cargo run`
draws the app's first frame into a picture instead of opening a window.
[Without a screen](site/src/content/docs/docs/getting-started.md#without-a-screen)
has the line for PowerShell.

## Run the examples

They need a copy of this repository. The first one compiles Skia from source, so
they also need [the tools for that](site/src/content/docs/docs/getting-started.md#compiling-skia-yourself):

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
- [Alpha plan](docs/alpha/plan.md) and [RFCs](docs/alpha/rfcs)

Div is licensed under Apache-2.0.
