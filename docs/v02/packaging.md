# Packaging the native SDK

This page is about the SDK for C and C++ programs. An app written in Rust is
packed with `div build`, which writes the program and its third-party notices
to `dist/`; see
[getting started](../../site/src/content/docs/docs/getting-started.md). No SDK has
been published. Its number 0.2.0 is its own, not the version of the Rust crates.

## Linux

The SDK tools can build for `x86_64-unknown-linux-gnu` and
`aarch64-unknown-linux-gnu`. Both shared libraries use Rustup's LLD
linker. Install `lld` if your Rust distribution omits it. Release builds use
ordinary system build tools and do not use the optional Chromium parity config.
The driver requires a clean worktree; `--allow-dirty` exists only for local
packaging tests and does not produce release-qualified evidence.

## Build inputs

- Rust 1.87 or newer with the requested GNU target.
- Clang or GCC, CMake/Ninja dependencies required by rust-skia, pkg-config,
  FreeType, Fontconfig, and OpenGL development headers.
- `objcopy`, `strip`, and `readelf` from binutils.
- `dpkg-deb` for Debian packages or `rpmbuild` and `rpm` for RPM packages.
- A clean source revision and the checked-in `Cargo.lock`.
- cargo-audit 0.22.2 installed with the separate Rust 1.94.1 toolchain, as
  described in [dependency review](dependency-review.md#required-security-check).
  Set `DIV_CARGO_AUDIT` to its executable path, or put it on `PATH`.

Build an SDK and Debian package for this machine.

```bash
SOURCE_DATE_EPOCH=$(git show -s --format=%ct HEAD) \
python3 tools/release/build_v02_linux.py \
  --format sdk --format deb
```

On Fedora, replace `deb` with `rpm`. Both SDK drivers default to the
host in `cargo -vV`. To name the Linux architecture explicitly,
pass `--target aarch64-unknown-linux-gnu` or `--target x86_64-unknown-linux-gnu`.
`--library-dir` accepts a directory with
prebuilt `libdiv_ffi.a` and `libdiv_ffi.so`; it exists for package
verification and never changes the artifact layout.

The SDK separates the debug symbols before packaging. RPM must preserve
that file so the checksum in the shared library's `.gnu_debuglink` still
matches. The driver turns off RPM's second strip and compares each staged
file's SHA-256 digest and each link target with the RPM manifest.

Every actual build performs the strict shared dependency security check before
creating artifacts. `--allow-dirty` and `--library-dir` do not bypass it.
`--verify-source` remains the generated-input and locked-metadata check without
an advisory audit; release CI runs the security checker separately before it. Fresh audit evidence
is kept outside the checkout under `DIV_DEPENDENCY_SECURITY_EVIDENCE_ROOT`
(the system temporary directory by default). A failed or incomplete audit stops
packaging and retains its diagnostics. Audit evidence is separate from the
deterministic package contents.

The SDK archive contains:

```text
include/divui/              generated C headers
lib/                        static/shared libraries
lib/pkgconfig/              relocatable divui.pc
lib/cmake/DivUi/            relocatable CMake package
debug/                      detached shared-library symbols
share/divui/examples/      C and Rust examples
share/divui/licenses/      project and bundled-font notices
share/divui/sources/backports/ verified local dependency backport sources
share/divui/DEPENDENCY-BACKPORTS.json
share/divui/divui.spdx.json
share/divui/BUILD-METADATA.json
```

Every binary artifact has a `.sha256` sidecar. One in-toto JSONL statement
records the Git revision, target, source epoch, and artifact digests. Tag CI
adds keyless signatures and GitHub artifact attestations; a local development
build is intentionally unsigned.

Required local backports are declared in the workspace root's
`workspace.metadata.div.dependency-backports` table; at present there are none.
Packaging requires the
exact declared package, source path, license, provenance, source inventory and
upstream archive identity in the resolved Linux graph. Missing provenance or a
symlink in the original manifest/source path stops the build before path
canonicalization. Other preexisting vendors remain supported. Discovered local
backports with `OPENUI-BACKPORT.json` are also checked against their complete
file inventories before packaging. The SDK includes
their source, original license and provenance. The SPDX package checksum
identifies the canonical retained source inventory; `sourceInfo` separately
records the unmodified upstream archive checksum and provenance checksum.
Missing, changed, extra or symlinked source files stop the build. The copied
source and notices receive the same deterministic metadata normalization as
the SDK.
Source verification and SDK metadata resolve `div-ffi/linux`, matching the
native library build and including its accessibility dependency graph.

Packaged Rust example manifests explicitly apply these sources at the example
workspace root. Independent Rust consumers must supply the same root patch or
use a compatible upstream fixed dependency graph; a patch in a Div
dependency manifest does not propagate.

## Consumer checks

From the directory containing the extracted SDK, run its C example
on the same architecture you built for.

```bash
sdk="$PWD/divui-sdk-0.2.0-$(uname -m)-unknown-linux-gnu"
export PKG_CONFIG_PATH="$sdk/lib/pkgconfig"
cc "$sdk/share/divui/examples/c/hello.c" $(pkg-config --cflags --libs divui) -o hello
LD_LIBRARY_PATH="$sdk/lib" ./hello
```

CMake consumers use `find_package(DivUi 0.2 CONFIG REQUIRED)` and link
`DivUi::DivUi`.

Both the Debian package and RPM install the library under `/usr/lib`.
If your distribution searches only `/usr/lib64` for 64-bit libraries, use
the SDK's paths when building and running the example.

```bash
export PKG_CONFIG_PATH="/usr/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cc /usr/share/divui/examples/c/hello.c $(pkg-config --cflags --libs divui) -o hello
LD_LIBRARY_PATH="/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ./hello
```

For CMake, pass `-DDivUi_DIR=/usr/lib/cmake/DivUi`.

## Windows

The experimental ZIP contains `div_ffi.dll`, its import library and a CMake
package. From a clean checkout with the [native C++ tools](../DEVELOPMENT.md#windows-msvc-on-x64-and-arm64),
build for the host and run a CMake consumer of the unpacked SDK.

```powershell
python tools/release/build_v02_windows.py --output out/sdk --smoke
```

Use `--target aarch64-pc-windows-msvc` or `--target x86_64-pc-windows-msvc`
to name the architecture explicitly. For a DLL you have already built,
pass `--library-dir` with the folder containing the DLL and its import library.
Both SDK drivers check the shared library's machine type against the target
before staging it. Run `--smoke` on a machine that can execute that target.

## Reproducibility

The Linux release driver normalizes ownership, permissions, mtimes, gzip headers,
tar order, Cargo codegen settings and package timestamps. It maps the Cargo
target directory to `/div/target` in the file names Rust embeds for generated
OpenGL bindings. CI builds each Linux SDK twice in isolated directories and
compares the archives before upload.
Publication is blocked if the two outputs differ, a dynamic dependency names
Chromium/Blink, generated files drift, or a package install/example test fails.

## Crates.io publication order

All supported crates carry both a local path and the exact registry version of
the workspace. Cargo deliberately cannot fully package a dependent crate until that
version of its Div prerequisites exists in the registry. Inspect every
package with `cargo package --list`, then publish and verify in this order:

1. `div-geometry` and `div-style-derive`;
2. `div-style` and `div-platform`;
3. `div-macros` and `div-text`;
4. `div-dom` and `div-svg`;
5. `div-canvas` and `div-layout`;
6. `div-paint`;
7. `div-compositor`;
8. `div-engine`;
9. `divui`.

Wait for registry propagation and run `cargo package --locked` before advancing
each level. `div-ffi` is distributed only in the native SDK, not crates.io.
`div-cli` and `div-components` are marked `publish = false` for now. No crate has
been published, and the names are not checked on crates.io.
