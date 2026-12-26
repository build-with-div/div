---
title: Getting started
description: Install the divui CLI, create an app, run it, change it and build it.
---

This guide takes you from nothing to a running app and a release build in
five steps. It works on Windows and Linux.

The command is `div`. The Rust package is still named `divui`; your code
imports it as `div`.

## Before you start

You need [Rust](https://rustup.rs) 1.85 or later, Git, Python 3, Ninja and
clang. The CLI checks all of this for you in the next step.

On Windows you also need the Visual Studio C++ build tools ("Desktop
development with C++") and LLVM in `C:\Program Files\LLVM` (or set
`LLVM_HOME`). Let Git use long paths, because fetching Skia can exceed
Windows' limit:

```sh
git config --global core.longpaths true
```

On Debian or Ubuntu you also need these packages:

```sh
sudo apt install build-essential clang libclang-dev ninja-build pkg-config python3 \
  libfontconfig1-dev libfreetype-dev libgl1-mesa-dev libegl-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

Div's windows on Linux are X11 windows. On a Wayland desktop they run through
XWayland; if yours does not have it, install the `xwayland` package.

## 1. Install the CLI

```sh
cargo install --locked --git https://github.com/build-with-div/div div-cli
div doctor
```

`div doctor` lists what a first build needs and how to get what is missing.
A warning does not stop a build. It changes nothing on your system.

## 2. Create an app

There are three templates. `default` is used below. `shadcn` starts you with
shadcn/ui components and a light and dark theme. `minimal` is one file;
the [notes tutorial](/docs/tutorial/) starts there. All three start from the
browser's own styles, so a heading is large and a button looks like a button
before you write any CSS.

```sh
div new my-app
cd my-app
```

```text
my-app/
├── Cargo.toml
├── assets/          # files shipped next to your binary
├── src/
│   ├── main.rs      # the app, its menu and its main window
│   ├── lib.rs       # app state
│   ├── app.rs       # the root view
│   ├── app.css      # its styles
│   └── menu.rs      # the app menu
└── tests/
    └── ui.rs        # headless UI tests
```

`Cargo.toml` names the commit of Div that your `div` command was built from,
so the project keeps building when Div changes. To move to a newer Div,
install the CLI again, make another project with it and copy the
`[dependencies]` and `[patch.crates-io]` tables of its `Cargo.toml` into
yours. They have to come from the same commit.

## 3. Run it

```sh
div dev
```

A window opens. `div dev` rebuilds and restarts the app each time you
save. The first build compiles the Skia graphics library and takes a while:
for the `minimal` template on CI machines it was about 8 to 11 minutes on
Linux and 14 to 16 minutes on Windows. Later builds are much shorter.

## 4. Change it

Open `src/app.rs`. The root view is plain Rust: markup in `view!`, classes
from the style sheet, and signals from the app state for the click count and
a status line.

```rust
use crate::State;
use div::prelude::*;

// The classes and rules in app.css.
stylesheet!(styles, "src/app.css");

pub fn root(state: State) -> ViewNode {
    current_document()
        .adopt_stylesheet(&styles::SHEET)
        .expect("the style sheet applies");
    let count = state.count;
    view! {
        <main>
            <h1>"my-app"</h1>
            <button class="primary" on:click={move |_| count.set(count.get() + 1)}>
                "Count"
            </button>
            <p>{match count.get() {
                1 => "Clicked 1 time".to_owned(),
                clicks => format!("Clicked {clicks} times"),
            }}</p>
            <p class="status" role="status">{state.status.get()}</p>
        </main>
    }
}
```

The styles are in `src/app.css`, which `stylesheet!` reads when the app
compiles. A misspelled property or an invalid value is a compile error, not a
silent no-op. States such as `:hover` and `:focus-visible` work as on the
web, and `light-dark()` picks a color for the system's light or dark setting:

```css
:root {
    color-scheme: light dark;
    --accent: light-dark(#2563eb, #3b82f6);
    --accent-hover: light-dark(#1d4ed8, #2563eb);
}

.primary {
    background-color: var(--accent);
    color: white;
}

.primary:hover {
    background-color: var(--accent-hover);
}
```

Change the heading or a color and save; the app restarts with your change.

The browser's styles come from one line in `src/main.rs`,
`.style_preset(StylePreset::BROWSER)`. Your rules win over them. Without that
line, elements start unstyled. See [Styling](/docs/concepts/styling/).

## 5. Build it

```sh
div build
```

You get a release binary with your `assets/` beside it in
`dist/my-app-<version>-<os>-<arch>/`. It is one native executable: no
browser runtime and no bundled webview.

## Stack size on Windows

Windows gives a program's main thread 1 MiB of stack, which a debug build of
a large screen can overflow. The templates include a `build.rs` that
reserves 8 MiB, as Linux and macOS do by default. If you write your own
`Cargo.toml`, copy it.

## Next

- [Tutorial](/docs/tutorial/): write a small notes app from one file.
- [Components](/components/): the shadcn/ui components of the `shadcn` template.
- [Views and `view!`](/docs/concepts/views/) explains markup and
  components, and [Elements](/docs/concepts/elements/) the elements
  every view is made of.
- The [Elements reference](/elements/) covers each element, such as
  the [button](/elements/button/) and [input](/elements/input/)
  in this app.
- [Testing](/docs/services/testing/) covers the tests in
  `tests/ui.rs`.
