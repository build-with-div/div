# Website track progress

## 31 December 2026 — Windows and Linux ARM64

The getting started, CLI and packaging pages under `site/src/content/docs/docs`
show how to check the architecture of Cargo and install a development
build for Windows 11 on ARM or Linux ARM64 with glibc.
`troubleshooting.mdx` covers an x64 Skia flag left in a project and a
Windows libclang DLL that cannot load in the native build script. It
also explains how to try processor drawing for a single launch if a
graphics overlay appears, or add a `--processor` option to an app.
`is-div-for-me.md` and `site/src/data/features.mjs` describe the experimental
platforms and link to the build instructions for the C and C++ SDK.
The public cover and release settings are unchanged.

On Windows ARM64 with Node 26.15.1, from `site/`, `npm ci --no-audit --no-fund`,
`npm test` (28 tests), `npm run check-reference` and
`node scripts/check-guide-examples.mjs` (42 examples) passed.
`npm run build -- --outDir ../out/site` built 78 pages. A local check of
the six edited pages resolved all 1,216 internal links including the new
ARM64 section. `npm run check-assets` and `npm run build:cover` passed.

I ran the guide's PowerShell command with 7.7 on Windows 11 ARM64 and
the dashboard from the [demo build](https://github.com/build-with-div/div/actions/runs/52786179674).
The dashboard opened and responded on an isolated desktop. I sampled
the loaded libraries after the window opened. The samples contained
neither Vulkan nor NVIDIA Game Proxy. All eleven demos gave the same
result with `DIV_RENDERER=processor`. With `DIV_RENDERER=vulkan`, all
eleven presented on the NVIDIA GPU and loaded both libraries. These
checks could not observe a banner on the user's desktop.

With [the ARM64 changes](https://github.com/build-with-div/div/pull/247)
merged and this guide on Ubuntu ARM64 under WSL,
`python3 -m unittest tools.framework.test_check_install_flow` passed 11
tests and `cargo test --locked -p div-cli` passed 111 on Rust 1.94.1.
On Rust 1.101, I installed the CLI with the `--branch main` command in
`services/cli.mdx`, using a private install directory. With a local
ARM64 Skia archive, `div doctor` found the build tools and `div new my-app`
pinned the app to `4234f72c` in both the manifest and lockfile.
See [CI](../../CI.md#arm64) for the shared build and install checks.

The [Windows queue job](https://github.com/build-with-div/div/actions/runs/52921639916/job/163842921310)
found that the troubleshooting sample was missing from the compiled
examples. At `b4456bdc` the same check on Linux ARM64 passed four tests
and failed `every_rust_sample_of_a_page_is_compiled`. At `483d9e53`
`site/showcase/src/snippets/fragments.rs` compiled the sample with
`App::new` and `App::builder`. All five tests passed on Linux ARM64.

```sh
cargo test --locked -p divui --features async,http,testing,dialog,menu,notification,tray --test site_pages
```

[Demos](../../demos.md#how-to-start-one) lists the ARM64 archive names
beside the launch instructions. It links to the overlay settings and
the development prerequisites. The old link to `README.md#build-on-arm64`
lost its target in the release update.

The Systems entries in `site/src/data/features.mjs` now give the scope of
the [native ARM64 checks](https://github.com/build-with-div/div/actions/runs/52911418797)
and the [eleven demo windows tested under XWayland](../2026-12-30-arm64.md).
The page still lists Wayland windows without XWayland as unavailable.
In `site/`, `node --test scripts/features.test.mjs scripts/home.test.mjs`
passed all 13 tests.

## 30 December 2026 — Native desktop UI and demo apps

The [landing page](../../../site/src/pages/index.astro) introduces Div as a
native Rust framework and describes matching Chromium as a rendering goal.
The [inline highlights](../../../site/src/styles/home.css) follow line breaks.
The [gallery](../../../site/src/pages/demos.astro) shows eleven apps and
links to their Rust projects and seventeen smaller examples. The dashboard
and Markdown editor also appear on the landing page.

On Windows, from `site/`, `npm test` passed 28 tests, `npm run check-assets`
and `npm run check-reference` passed, `node scripts/check-guide-examples.mjs`
checked 42 examples and `npm run build` built 78 pages. Local Chrome checks
covered the highlights, gallery controls, keyboard dismissal, reduced motion
and responsive layout. The [capture and test record](../2026-12-30-demo-gallery.md)
describes the assets, Windows and Linux runs and remaining limits. These
checks do not measure rendering parity or standards coverage.
