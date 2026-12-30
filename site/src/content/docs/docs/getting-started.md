---
title: Getting started
description: Install the divui CLI, create an app, run it, change it and build it.
---

This guide takes you from nothing to a running app and a release build in
six steps. It works on Windows and Linux. To see what Div can do before you
install anything, download the demo programs of
[the release](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1).

The command is `div`. The Rust package is still named `divui`; your code
imports it as `div`.

## Before you start

The first alpha release and its demo downloads target x64 Windows and Linux.
The development branch also builds native apps for Windows 11 on ARM and
Linux ARM64 with glibc. ARM64 support is experimental. Allow 15 GB for the
first app and install the tools under
[Compiling Skia yourself](#compiling-skia-yourself).

For either architecture, install [Rust](https://rustup.rs) 1.87 or later,
Git and C++ build tools before step 1. Allow about 8 GB of disk space on x64.
`div doctor` checks the tools after step 1. Installing, creating an app and its first build need the internet, for
GitHub and crates.io.

Div draws with the Skia graphics library, which is written in C++. Where a
finished Skia fits your system, `div` downloads that. Where none does, your
first build compiles Skia, which takes longer and needs more tools: see
[Compiling Skia yourself](#compiling-skia-yourself). `div doctor` says which of
the two you get, and why.

### Windows

Install these, then open a new terminal so that it finds them:

- [Rust](https://rustup.rs) and [Git](https://git-scm.com).
- The [Visual Studio C++ build tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/),
  with the workload "Desktop development with C++".

For native ARM64, run `rustup default stable-aarch64-pc-windows-msvc`.
Select the MSVC ARM64 build tools and Windows SDK in Visual Studio Installer
and install ARM64 LLVM for clang-cl and libclang.dll. Check that the
`host` line from `cargo -vV` says `aarch64-pc-windows-msvc`. Windows on ARM
can also run x64 Cargo, which builds an x64 app.

Let Git use long paths, because fetching Skia can exceed Windows' limit:

```sh
git config --global core.longpaths true
```

### Linux

Install Rust from [rustup.rs](https://rustup.rs). On Debian or Ubuntu, install
these packages:

```sh
sudo apt install git curl build-essential pkg-config \
  libfontconfig1-dev libfreetype-dev libgl1-mesa-dev libegl-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcursor1 libxi6
```

For native ARM64, run `rustup default stable-aarch64-unknown-linux-gnu`.
Check that the `host` line from `cargo -vV` says `aarch64-unknown-linux-gnu`.
Use the distribution's native clang and clang++ to compile Skia.

On Fedora, `div doctor` prints the `dnf` command for the libraries that are
missing.

Div's windows on Linux are X11 windows. On a Wayland desktop they run through
XWayland; if yours does not have it, install the `xwayland` package.

## 1. Install the CLI

**On ARM64** install the [CLI from the development branch](/docs/services/cli/#arm64).
Use `--branch main` in place of `--tag v0.1.0-alpha.1` in the command below.
New apps use the exact commit that built the CLI.

**On x64** install the release from its tag.

```sh
cargo install --locked --git https://github.com/build-with-div/div --tag v0.1.0-alpha.1 div-cli
```

Then check the tools on your machine.

```sh
div doctor
```

This takes a few minutes and downloads about 850 MB, which become 2 GB on disk.
Nearly all of it is the sources of Skia, which your first app uses too. Cargo
warns that several patches were `not used in the crate graph`. That is expected:
they are for apps, not for the command.

`div doctor` lists what a first build needs and how to get what is missing.
A warning does not stop a build. It changes nothing on your system. If the
terminal does not find `div`, open a new one: Cargo puts it in `.cargo/bin` in
your home folder, which rustup adds to `PATH`.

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

For another template, add its name: `div new my-app --template shadcn`.

```text
my-app/
├── Cargo.toml       # the app's package, and the Div it uses
├── Cargo.lock       # the exact versions; keep it in Git
├── build.rs         # a larger stack on Windows, see below
├── .cargo/
│   └── config.toml  # where Skia comes from; leave it as it is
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

The package and its program are called `my_app`: `div new` writes `_` for each
`-`, because names in Rust code cannot contain a `-`.

`Cargo.toml` names the commit of Div that your `div` command was built from,
so the project keeps building when Div changes. To move to a newer Div,
install the CLI again with the tag of the newer release, make another project
with it and copy the `[dependencies]` and `[patch.crates-io]` tables of its
`Cargo.toml` into yours. They have to come from the same commit.

## 3. Run it

```sh
div dev
```

A window opens. `div dev` rebuilds and restarts the app each time you
save a Rust file, and shows a changed CSS file in the open window. The first
build compiles Div and takes a while. With a finished Skia it
took 2 to 5 minutes for the smallest template, in three runs on Windows and three
on Linux with eight build jobs and every package already downloaded. Packages that
the `div` command itself does not need are downloaded first. Later builds are
much shorter.

`div dev` says so when you close the window, keeps running, and opens it again
at your next change. Press Ctrl+C in the terminal to end it.

### Without a screen

On a server, in a container or over SSH, the app can save a picture and exit
without opening a window. Div runs finite startup animations for up to three
seconds on the document clock, without waiting in real time. Loops stay on
their first frame.

```sh
DIV_RENDER_PNG=first-frame.png cargo run
```

In PowerShell on Windows:

```powershell
$env:DIV_RENDER_PNG = "first-frame.png"; cargo run; Remove-Item Env:DIV_RENDER_PNG
```

The tests in step 5 need no screen either.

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

Change a color in `src/app.css` and save. The open window shows it at once, and
the count stays. A mistake in the CSS is printed in the terminal with its line,
and the window keeps the old style.

Change the heading in `src/app.rs` and save; the app restarts with your change.
It is a new start, so the count is 0 again. If your change does not compile, the
terminal shows the error and the old window stays open.

The browser's styles come from one line in `src/main.rs`,
`.style_preset(StylePreset::BROWSER)`. Your rules win over them. Without that
line, elements start unstyled. See [Styling](/docs/concepts/styling/).

## 5. Test it

The tests in `tests/ui.rs` click the button and look at the picture, without a
window. Two of them compare the picture with an accepted one. A new project has
none, so `cargo test` fails until you record them. On Linux:

```sh
DIV_UPDATE_SNAPSHOTS=1 cargo test
```

In PowerShell on Windows:

```powershell
$env:DIV_UPDATE_SNAPSHOTS = "1"; cargo test; Remove-Item Env:DIV_UPDATE_SNAPSHOTS
```

Look at the pictures in `tests/snapshots` and keep them in Git. From then on
`cargo test` passes until the app looks different. More in
[Testing](/docs/services/testing/).

## 6. Build it

```sh
div build
```

The first `div build` compiles Div once more, for the release profile, so it
takes about as long as the first `div dev`.

You get a release binary with your `assets/` beside it in
`dist/my_app-<version>-<os>-<arch>/`, for example
`dist/my_app-0.1.0-windows-x86_64/` or `dist/my_app-0.1.0-linux-aarch64/`.
The folder contains one native executable. `THIRD-PARTY-NOTICES.txt` beside it
holds the licences of the code in it; ship it with the app.

A PC that runs the app needs a little more: on Windows Microsoft's Visual C++
runtime, on Linux some common system libraries. See
[What your users need](/docs/guides/packaging/#what-your-users-need).

## Compiling Skia yourself

`div` compiles Skia from source where no finished one fits: on a Linux with an
older C library, with an older Visual Studio, after you changed Skia's features
or options, where a variable or a Cargo configuration file of yours says so or
names another Skia, or when the download fails. It says so in one line with the
reason.
To compile it although a finished one fits, add a line to `Cargo.toml`:

```toml
[package.metadata.div]
skia = "source"
```

The finished Skia is what this build makes on GitHub's machines, with the same
sources and options; [Rendering](/docs/rendering/#a-finished-skia) says what
that means for pixels.

You need about 15 GB of free disk space and more tools. On Windows:

- [Python 3](https://www.python.org/downloads/), with "Add python.exe to PATH"
  switched on in its installer.
- Ninja: `python -m pip install ninja`, or put `ninja.exe` from
  [its releases](https://github.com/ninja-build/ninja/releases) in a folder on
  your `PATH`.
- [LLVM](https://github.com/llvm/llvm-project/releases), which contains clang.
  Leave it in `C:\Program Files\LLVM`. If it is somewhere else, set
  `LLVM_HOME` to its folder and `LIBCLANG_PATH` to the `bin` folder in it.

On Debian or Ubuntu:

```sh
sudo apt install clang libclang-dev ninja-build python3
```

The build also fetches tools and libraries from Google's servers
(`googlesource.com` and `chrome-infra-packages.appspot.com`), which a company
network may block. For the `minimal` template on CI machines the first build took
about 8 to 11 minutes on Linux and 14 to 16 minutes on Windows, and the first
`div build` compiles Skia once more.

On Windows the project's folder cannot be deep: Ninja stops at paths of 260
characters. `div doctor` and `div new` check that and say what to do. A folder
near the drive's root for all that Cargo compiles is enough in most cases:

```powershell
$env:CARGO_TARGET_DIR = "C:\t"
```

## Stack size on Windows

Windows gives a program's main thread 1 MiB of stack, which a debug build of
a large screen can overflow. The templates include a `build.rs` that
reserves 8 MiB, as Linux and macOS do by default. If you write your own
`Cargo.toml`, copy it.

With 8 MiB, elements may nest 128 levels deep, and 32 in a debug build. A much
deeper tree ends the program, so limit the depth where it follows from data, as
in a comment thread.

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
