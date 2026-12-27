# `div new`: names, paths and the snapshot step

- **Names:** an app called `app` or `menu` did not compile, because the module it imports hid the crate of the same name in one `use`. The `default` and `shadcn` templates write `use ::<crate>::{...}` now.
- **Names that cannot work are refused before a file is written** (`refuse_taken_name` in `crates/div-cli/src/new.rs`): Rust 2021's keywords, `std`, `test` and `div` in the two templates with a library, `div-components` in `shadcn`, Cargo's own folders (`build`, `deps`, `examples`, `incremental`) everywhere, and on Windows its device names (`con`, `com1`). `minimal` is only a program and compiles under the other names, so it still takes them.
- **Snapshots:** on Windows `div new` prints a command that PowerShell and cmd both know, and the one for Git Bash. The comments in `tests/ui.rs` name both. The guide's form for PowerShell works as well.
- **`--framework-path`:** paths are TOML basic strings with escapes, so an apostrophe is fine. A checkout on a network share (`\\server\share`) keeps its two leading slashes.
- **`dist/`:** the guide already names `dist/my_app-...`; a test now compares it with the templates.
- **How it was checked:** every template was generated under 35 names and compiled with `cargo check --all-targets` on Windows; the UI tests of `default` and `shadcn` recorded their snapshots with the printed command and then passed without it.
- **The `cd` line** that `div new` prints has quotes around a folder that needs them, such as one with a space.
- **Gap:** an app from the public repository was not compiled, as that needs the network.
