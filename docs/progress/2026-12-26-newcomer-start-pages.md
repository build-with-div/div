# The first pages, read as a newcomer (26 December 2026)

The README, getting started, the page on apps and windows, the development
guide and the C ABI README were read as a newcomer would and compared with
the CLI, its templates and the public interfaces.

- The README starts with `div new`, lists the pages to read first with the
  files that hold their code, and says that nothing is on crates.io.
- Getting started names each Windows tool, shows every file `div new` writes,
  explains the first `cargo test`, which fails until snapshots are recorded,
  and gives the real name of the folder in `dist/`.
- The C ABI README has a quick start: a picture, then a window with a button.
- The development guide has CI's Skia settings for Linux.

Named gaps, in the code and not changed here:

- On Windows `div dev` cannot build again while the app is open, because the
  linker cannot replace the running program. README, getting started and the
  page of the `div` command say to close the window first; remove those lines
  with the repair.
- `div new` inside a copy of Div's repository writes the project and then
  fails, because Cargo counts the folder to Div's workspace. The same three
  pages say so.
- `div new` prints `DIV_UPDATE_SNAPSHOTS=1 cargo test` on Windows too, where
  PowerShell does not accept it (`crates/div-cli/src/template.rs`).
- The program is `my_app` for `div new my-app`
  (`crates/div-cli/templates/*/Cargo.toml.tmpl`).
- The comment on `divui_app_run` in `include/divui.h` names Linux only.
- The C ABI cannot create headings, paragraphs, links or labels, and takes no
  style sheet.

## Verification

On Windows:

- The quick start's `hello.c` and `counter.c`, the latter as C11 and as C++17
  with `-Wall -Wextra`, compile and link against a debug `div_ffi.dll` in the
  x64 Native Tools environment. In Visual Studio's default (32-bit) developer
  environment linking fails, so the README names the x64 prompt.
- `hello_c` prints its line. `counter.c` against the library without a window
  reaches `divui_app_run` and prints the documented error. With two clicks
  dispatched to its document it draws "Clicked 2 times".
- `python -m unittest tools/framework/test_check_install_flow.py`: 7 passed;
  the script still finds its commands in the guide.
- In `site`: `node scripts/check-guide-examples.mjs`, `npm run check-assets`,
  `npm test` (19 passed), `npm run check-reference` and `npm run build`
  (62 pages); the changed pages have no broken internal link.
- The README's Rust program, and the short forms on the page about apps and
  windows, compile against `divui` with `async` (a temporary test, not kept).

Not run: the window of `counter.c`, the C commands for Linux, and `div new`,
`div dev` and `div build` from start to end.
