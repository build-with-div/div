# CI gates and the clean install

- **What:** every step of `.github/workflows/ci.yml` that runs on a PC was run on `next`, and what failed was repaired: format, manifests, stale generated files, a file in no module, test names, documentation links.
- **C ABI (`tools/ffi/verify_abi.py`):** seven C programs failed at 1.25x to 3x, because pages are laid out in device pixels now. Their sizes come from Chromium 147 at real zoom: `tests/fidelity/fixtures/c-example-geometry-v1` and `font-relative-units-v1`, on Linux and Windows. `examples/c/device_pixels.h` has the three rules (scrollbars, borders and scroll offsets are whole device pixels), and `crates/divui/tests/c_example_geometry.rs` compares Div with each recorded value.
- **Found by it:** the scroll range of a table with a stable gutter was too long by the gutter (`ScrollArea::table_gutters`).
- **Canvas:** an `<img>` that is still loading draws nothing and gives no pattern, also over an older picture (`image-element-v1/canvas-source-linux.json`).
- **`.github/workflows/install-flow.yml`:** follows the getting-started guide on empty machines, up to the first frame of a new app, and records the times. `tools/framework/check_install_flow.py` reads the commands from the guide.
- **Found by it:** with a shared target folder Cargo never rebuilt a CLI installed from Git, so an upgrade kept the old program and `div new` pinned the old commit (`crates/div-cli/build.rs`).
- **`.github/workflows/api-reference.yml`:** builds the API documentation with warnings as errors.
- **Not run on GitHub yet:** both workflows; see `docs/CI.md`.
- **Gap:** a table row and a row group lack the default `vertical-align: middle`; Div gives elements made by the API only their default `display`.
