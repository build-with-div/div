# The finished Skia

This page covers the developer checkout. For the crates.io build, follow
the [five-host registry procedure](registry-distribution.md#rehearse-the-github-release).
The binding, native lock and release tag differ.

New projects install a compiled Skia when the lock file has a published archive
that fits. Until then they compile it from source. This page is for people who work on Div.
[`div skia`](../site/src/content/docs/docs/services/cli.mdx) describes what a user
sees.

| Part | Where |
| --- | --- |
| Makes the archives | `.github/workflows/skia-archives.yml`, by hand, publishes nothing |
| Names them, with address and SHA-256 | `skia-archives.lock`, compiled into the `div` command |
| Writes that file, packs, tries | `tools/release/skia_archives.py` |
| Chooses, downloads, checks | `crates/div-cli/src/skia_route.rs` and `archive.rs` |
| Installs | rust-skia's own build script, from a local file |

## What is in one

What rust-skia's build script leaves in its output folder: the static libraries,
`bindings.rs`, and `THIRD-PARTY-NOTICES.txt` with the licence texts of everything
in them. The texts come from the same list as those of the demo programs and of
`div build`. `div build` names the libraries in an app's notices whether Skia was
compiled or installed.

An archive depends on rust-skia's commit, on the options in
`crates/div-cli/src/skia.rs`, on the Skia features and on the compilers. It does not
depend on Div's commit, so one release of archives serves many versions of Div.
The workflow compares the three templates with the examples built with the
platform's desktop feature. All must use the same Skia features, including
Vulkan. The headless workspace defaults omit Vulkan.

| Runner | Rust target | Runtime checked by `div` |
| --- | --- | --- |
| Ubuntu 24.04 | `x86_64-unknown-linux-gnu` | glibc |
| Ubuntu 24.04 ARM64 | `aarch64-unknown-linux-gnu` | glibc |
| Windows Server 2025 | `x86_64-pc-windows-msvc` | MSVC |
| Windows 11 ARM64 | `aarch64-pc-windows-msvc` | MSVC |
| macOS 15 on Apple silicon | `aarch64-apple-darwin` | macOS |

Each target has its own archive and Skia options hash. Only x64 uses
`-msse3`. The Mac's has Metal in place of Vulkan and runs on macOS 11 and later.
The lock generator rejects a missing or duplicate target, a different rust-skia
revision or options that disagree with that target's build.

**One archive for all profiles.** On Linux rust-skia hands Cargo's optimization
level to Skia's compiler and leaves it out of an archive's name
(`tools/skia_prebuilt.py` is Windows-only for that reason). Div's options end with
`-O2`, which wins, and every template sets `opt-level = 3` for `skia-bindings` in
both profiles, so all profiles compile the same Skia. The workflow compiles in a
project of `div new` and stops if a compiler command of Skia's lacks one of Div's
options or does not end up at `-O2` after Cargo's `-O3`.

**The C++ library.** An archive needs the glibc it was compiled against or a
later one, and on Windows the MSVC toolset or a later one. On a Mac the library
belongs to the system, and the archive needs the macOS it was compiled for or a
later one. The lock file has these versions, and `div` compares them with the
system's.

## How a project uses one

`.cargo/config.toml` sets `FORCE_SKIA_BINARIES_DOWNLOAD` and a `SKIA_BINARIES_URL`
that is a local file: `file://../../../../../div-skia/<id>/skia-binaries-{key}.tar.gz`.
rust-skia's build script runs in `<Cargo's home>/git/checkouts/<repository>/<commit>/skia-bindings`,
so that is a folder in Cargo's home. The file names no user's folder and is the
same for everyone who works on the project. The build itself never uses the
network for Skia, and what it installs was checked before. Variables in the
environment win over that file, and Cargo adds those of configuration files in the
folders above. If one of them would make rust-skia compile, or install another
archive, `div` sets the project to compile Skia and names it as the reason.

`div new`, `div dev`, `div build` and `div skia` choose again each time. The archive
is hashed each time, and downloaded again if it is not what the lock says. Known
limits:

- Plain `cargo` on a machine that has never had the archive stops with
  "Downloading of binaries was forced but failed". `div skia` once is the way out.
  rust-skia has no way to fall back after a forced download.
- Cargo still fetches the sources of Skia with rust-skia's repository, about
  850 MB, although they are not compiled.
- The repository's own examples compile Skia from source.

## Publish archives

1. Start the workflow: `gh workflow run skia-archives.yml --ref main`. It compiles
   Skia on all five native runners, packs it, and builds and runs an app with
   each archive with Ninja and clang out of reach.
2. Read the artifacts and write the lock:

   ```bash
   gh run download <run> --dir out/skia-artifacts
   python tools/release/skia_archives.py lock out/skia-artifacts --number 1
   ```

   The script looks into each archive, compares it with its manifest, hashes it
   and prints the tag of the release, `skia-<commit>-<number>`.
3. Try them on your own machine:

   ```bash
   cargo build --locked --package div-cli
   python tools/release/skia_archives.py try out/skia-artifacts --div target/debug/div --work <new folder> --release
   ```

4. Make the release with that tag and the five `.tar.gz` files, not marked as the
   latest one. Only then merge the new lock: until the files are public, a `div` with
   these hashes tries to download them, says that it cannot, and compiles Skia.

The README and the guide ask a newcomer only for Rust, Git and the C++ build
tools. That is enough once the lock has hashes. A version released before that
sends every newcomer to the section about compiling Skia.

Never replace or delete a file of such a release. Every `div` out there names its
address and hash, and would fall back to the source.

`DIV_SKIA_LOCK=<file>` gives `div` another lock file, whose addresses may also be
`file://` or this machine's `http://127.0.0.1:<port>`. `try` uses it.

## When something changes

After a change of rust-skia's commit, of Div's options or of a compiler, the
archives no longer belong to the code, and a test of `div-cli` fails for the first
two. Empty the hashes with the next number, so that `div` compiles Skia in the
meantime, and make new archives:

```bash
python tools/release/skia_archives.py unlock --number 2
```

## The length of paths on Windows

Only a build from source has the limit in `crates/div-cli/src/path_length.rs`. Ninja
hands each header that clang reports to Windows' `GetFullPathNameA`, which fails
when the build folder and the header's relative path have more than 259 characters
together. The longest such path in Div's build ends with
`third_party/externals/harfbuzz/src/OT/Layout/GSUB/ReverseChainSingleSubstFormat1.hh`.
`tools/framework/test_path_limit.py` measures the limit with Ninja, without Skia.
