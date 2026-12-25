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
  libfontconfig1-dev libfreetype-dev libgl1-mesa-dev libegl-dev libwayland-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev
```

## 1. Install the CLI

```sh
cargo install --locked --git https://github.com/build-with-div/div div-cli
div doctor
```

`div doctor` lists what a first build needs and how to get what is missing.
A warning does not stop a build. It changes nothing on your system.

## 2. Create an app

There are three templates. `default` is used below. `shadcn` starts you with
shadcn/ui components and a light and dark theme; the
[tutorial](/docs/tutorial/) builds a small app from it. `minimal` is one
file.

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
│   └── menu.rs      # the app menu
└── tests/
    └── ui.rs        # a headless UI test
```

## 3. Run it

```sh
div dev
```

A window opens. `div dev` rebuilds and restarts the app each time you
save. The first build compiles the Skia graphics library and takes a while:
for the `minimal` template on CI machines it was about 8 to 11 minutes on
Linux and 14 to 16 minutes on Windows. Later builds are much shorter.

## 4. Change it

Open `src/app.rs`. The root view is plain Rust: markup in `view!`, styles as
`style:` attributes, and signals from the app state for the click count and
a status line.

```rust
use crate::State;
use div::prelude::*;

pub fn root(state: State) -> ViewNode {
    let count = state.count;
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:align-items="center"
            style:justify-content="center"
            style:gap="16px"
            style:min-height="100vh"
            style:font-family="sans-serif"
        >
            <h1 style:font-size="24px">"my-app"</h1>
            <button
                style:padding="8px 20px"
                style:font-size="16px"
                on:click={move |_| count.set(count.get() + 1)}
            >
                "Count"
            </button>
            <p>{match count.get() {
                1 => "Clicked 1 time".to_owned(),
                clicks => format!("Clicked {clicks} times"),
            }}</p>
            <p style:color="#555555">{state.status.get()}</p>
        </div>
    }
}
```

Change the heading or a color and save; the app restarts with your change.
A misspelled property or an invalid value is a compile error, not a silent
no-op.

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

- [Tutorial](/docs/tutorial/): finish a small app with shadcn/ui components.
- [Views and `view!`](/docs/concepts/views/) explains markup and
  components, and [Elements](/docs/concepts/elements/) the elements
  every view is made of.
- The [Elements reference](/elements/) covers each element, such as
  the [button](/elements/button/) and [input](/elements/input/)
  in this app.
- [Testing](/docs/services/testing/) covers the tests in
  `tests/ui.rs`.
