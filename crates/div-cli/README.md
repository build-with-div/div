# Div CLI

The `div` command creates and builds native desktop apps in Rust.
Release binaries and installations from the packaged crate select the
matching `divui` release on crates.io.

```sh
div doctor
div new my-app
cd my-app
div dev
div build --locked
```

Choose `--template minimal` for a counter or `--template shadcn` for the
component kit. The default template includes a menu, dialog and UI tests.
Building apps requires Rust and the platform build tools. Check `div skia`
to see which native libraries the app uses.

For an existing Rust app, add the matching `divui` package with the
`desktop` feature. Run `div skia --init` in its directory before the first
`cargo build`. This creates `.cargo/config.toml` and refuses to replace
either existing Cargo configuration file. Use `div skia` on another machine
after cloning an app that already contains the generated settings.

Contributors can pass `--framework-path <checkout>` to `div new`. A CLI
built in the Div workspace uses its Git revision by default until the
registry release is verified.
