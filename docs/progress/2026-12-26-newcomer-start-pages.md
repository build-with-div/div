# The first pages, read as a newcomer (26 December 2026)

The README, getting started, the page on apps and windows, the development
guide and the C ABI README were followed step by step and compared with the
CLI, its templates and the public interfaces.

- The README starts with `div new`, lists every page with the file that holds
  its code, and says that nothing is on crates.io.
- Getting started names each Windows tool, shows every file `div new` writes,
  explains the first `cargo test`, which fails until snapshots are recorded,
  and gives the real name of the folder in `dist/`.
- The C ABI README has a quick start: a picture, then a window with a button.
- The development guide has CI's Skia settings for Linux.

Verification: see the last section. Named gaps, in the code and not changed:

- `div new` inside a copy of Div's repository writes the project and then
  fails, because Cargo counts the folder to Div's workspace.
- `div new` prints `DIV_UPDATE_SNAPSHOTS=1 cargo test` on Windows too, where
  PowerShell does not accept it.
- The program is `my_app` for `div new my-app`.
- The comment on `divui_app_run` in `include/divui.h` names Linux only.
- The C ABI cannot create headings, paragraphs, links or labels, and takes no
  style sheet.

## Verification

