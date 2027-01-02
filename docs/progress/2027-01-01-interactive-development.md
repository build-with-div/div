# Interactive development in the Div workspace

1 January 2027. Framework track.

## Which build to use

The workspace's standard development settings favor rebuilds when
editing Div. Scrolling in a large example can spend most of its time in
unoptimized Rust. The Div CLI already optimizes dependencies in new
apps. Its wildcard applies only to dependencies outside the workspace,
so copying that setting alone leaves the Div libraries unoptimized in
the repository's own examples.

The opt-in `dev-ui` profile in the root `Cargo.toml` lists those libraries
explicitly. It inherits from `dev` and leaves the example and component
code at level 0 with full debug information and incremental compilation.
The libraries use level 2 and keep line tables. Skia bindings use level
3. The libraries skip the incremental cache to reduce disk use. Editing
a library can cost more in this profile. A separate target subdirectory
also takes space if both profiles are kept.

The README and [development guide](../DEVELOPMENT.md#interactive-development)
give the launch command. The default development, test and release
settings and the app templates are unchanged. Improving the compiler
settings does not address event delivery on its own. See
[Windows frame pacing](2027-01-01-windows-pacing.md).

## Working branch

I tested on Windows ARM64 with MSVC, a populated Cargo cache, prebuilt
Skia, three build jobs and an empty `dev-ui` directory. A separate
rendering check was running during the build, so these times describe
this run only. I used `bf151888cc31` as the parent and ran

```powershell
python -m unittest tools.release.test_verify_crates
python tools/release/build_v02_linux.py --verify-source
cargo build --locked --offline --profile dev-ui -p components-gallery --features windows
cargo build --locked --offline --profile dev-ui -p components-gallery --features windows
cargo run --locked --offline --profile dev-ui -p components-gallery --features windows
cargo run --locked --offline --profile dev-ui -p components-gallery -- --frame-times --check
```

Both release checks passed. I used `--message-format=json` to inspect
Cargo's build records. The example and components used the application
settings. Div, winit and Skia used the library settings. Debug assertions
and overflow checks stayed on. The initial Windows build took
235.9 seconds and occupied 2.68 GB on disk. This counts NTFS
allocation once per file ID, including the executable. With no edits,
Cargo reused its artifacts in 0.39 seconds.

For the two run commands I built each configuration and launched the
emitted executable directly. The Windows build opened a responsive
1920 × 1350 client on a private desktop. The separate headless
build completed all 11 gallery frame checks. This is a local check of
the profile and examples. It does not establish renderer qualification.

## Earlier cache comparison

Before integration I compared two builds of a private gallery using
the same app and Div sources. The only profile difference was the
incremental cache for dependencies and the Div libraries. Both used
level 2 for these libraries, the same prebuilt Skia, Windows ARM64,
three jobs and a separate clean target. The app and its local component
package kept incremental compilation. These results describe that app.
They are separate from the workspace checks above.

| Cost | Original caching | App and component caching |
| --- | ---: | ---: |
| Target GB | 2.851 | 1.397 |
| Incremental GB | 1.621 | 0.166 |
| Clean build, seconds | 215.0 | 203.4 |
| App edit, seconds | 1.79 | 1.77 |

I ran the equivalent of `cargo build --locked --offline --profile dev-ui`
after each edit. The app edit time is the median of four changes to
the window title. Only the app rebuilt each time. Each clean build ran
once. The smaller cache saved 51.0% of that app's target size.
