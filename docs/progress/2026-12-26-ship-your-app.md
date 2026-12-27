# Guide "Ship your app" (26 December 2026)

- New page `site/src/content/docs/docs/guides/ship-your-app.mdx`: from a finished app to NSIS, MSI, deb and AppImage with cargo-packager, then files read at run time, licences, signing, updates and a checklist.
- `div build --folder <name>` writes to a folder whose name stays the same, so that a packager can be pointed at it. It takes one name, not a path, and replaces only a folder that is empty or that an earlier build made, which has the app's program and the notices in it. The program alone is not enough: `target/release` has it too.
- `div build` on Windows also writes `<id>.ico` beside the program. NSIS takes only ICO files for the installer's icon.
- The `default` template has the packager's settings as comments. New apps get an id without `_` (`com.example.my-app`), because cargo-packager allows only letters, digits, `-` and `.` in an identifier.
- `crates/div-cli/src/packager.rs` (tests only) turns the template's block on, reads it with `cargo metadata`, and compares every key and value type with the documentation of cargo-packager 0.11.8. It does the same for each example on the page, and holds the deb package lists of both equal to the libraries that `tools/release/package_demos.py` knows.
- `crates/div-cli/tests/build_folder.rs` builds a small app into `dist/app` as a packager would, raises its version, and builds again: a `--locked` build stops while `Cargo.lock` has the old version and leaves the old folder alone; after `cargo update --workspace` the folder holds the new program and nothing old.
- `examples/guides/ship_your_app.rs` finds the `assets` folder of an installed app. The page shows this file, and `crates/divui/tests/guides.rs` compiles and tests it.

## Sources of the settings

cargo-packager 0.11.8's documentation on docs.rs, its page on docs.crabnebula.dev, its README, changelog and configuration schema, read on 26 December 2026. The schema on its main branch has one key more than 0.11.8 (`linux.desktopFileName`); the page does not use it.

The settings' names and meanings and every link on the page were checked again on 27 December 2026.

## Verification

`cargo test -p div-cli`: 70 passed on Windows. On Linux 69 passed before the last change, which made `--folder` ask for the notices too; the tests have not run there since. `cargo test -p divui --features async,http,testing --test guides -- ship_your_app shipped_file`: 2 passed on Windows; a third test is for Linux and has not run there. The site was not built.

## Named gaps

- **No installer has been made with these settings.** cargo-packager was not installed or run. The page says so at the top.
- cargo-packager's documentation does not say where `usr/lib` files of `resources` go exactly, which picture formats each package takes from `icons`, or what a relative path is relative to when `--config` names a file elsewhere. The page depends on none of them: it installs Linux assets with `files`, says what to do when an icon is missing, and keeps its settings in `Cargo.toml`.
- `resources` has no per-system form, so assets are in Linux packages twice when an app installs them separately.
- The deb entry the packager writes has no `StartupWMClass`; the page shows a template that adds it.
- The Pacman package is made by default on Linux, but neither the page nor the template lists its dependencies.
- The Visual C++ runtime is left to the author. Linking it into the program was not tried.
- The `minimal` and `shadcn` templates have no packager block.
- `div build` packs one program. An app with a second one, such as a helper, has to add it with the packager's own settings; the page does not show that.
- The Windows program gets an icon but no version or company text, which Explorer shows in a file's properties.
