# `div dev` on Windows and `div new` inside a workspace (26 December 2026)

Owning subsystem: `crates/div-cli`. No layout or paint output changes.

## `div dev` could not rebuild an open app on Windows

- **Seen:** in the new test, before the repair, the first save after `div dev`
  ended with `failed to remove file ...\target\debug\dev-loop.exe`, `Access is
  denied. (os error 5)`. So does every save while the app is open.
- **Cause:** the app ran from the file Cargo replaces, and Windows locks the
  file of a running program.
- **Repair:** on Windows the app runs from a copy in the same folder,
  `my_app.dev-1.exe`, or `dev-2` while the first runs (`dev.rs`,
  `copy_beside`). The folder stays the same because apps can load DLLs from it.
  The copy is made before the old app closes, so a failed build or copy leaves
  that app running, as the guide says. Linux still starts Cargo's own file.
- **Test:** `tests/dev_loop.rs` runs the real `div dev` on a small program:
  start, save, restart, a failed build that leaves the app running, a repaired
  one. A thread of the program panics with `RUST_BACKTRACE=1`, which keeps the
  `.pdb` open too; Cargo replaces that file without trouble.

## `div new` inside another Cargo project made an app Cargo refuses

- **Seen:** the README's own steps ended with `current package believes it's in
  a workspace when it's not`.
- **Cause:** the README ran `div new` in the clone, and no template had a
  `[workspace]` table, so Cargo took the clone's root as the app's workspace.
- **Repair:** the three templates have an empty `[workspace]` table. An outer
  workspace whose `members` match the new folder stops loading then, because
  Cargo allows one root; `div new` checks this and names the manifest that
  needs an `exclude`. The hint after a failed resolution says to delete the
  folder before trying again.
- **Test:** `new::tests::an_app_inside_another_workspace_is_its_own_workspace`,
  with all three templates.

## Found next to it: `div build` and a running app

`div build` cleared `dist/<name>-...` file by file. With the app of an earlier
build open, Windows refused the program, but files beside it could already be
gone. `div build` now removes the program first, and stops with a message that
says to close the app. Test:
`release::tests::a_running_program_keeps_its_folder_whole`.

## The guides

The README, the getting-started guide and the page of the `div` command no
longer say to close the window before saving, or to keep an app outside a copy
of this repository.

## Verify

`cargo test -p div-cli`

## Left

- `div dev` leaves up to two copies of the program in the target folder until
  `cargo clean`. More are left only when several sessions run the same app.
- The loop test uses a program without a window. No test runs `div dev` with a
  Div app.
- When the outer workspace did not load before `div new` either, `div new`
  gives no warning about it.
