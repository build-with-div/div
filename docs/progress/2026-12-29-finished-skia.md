# A finished Skia for new projects

Owner: framework (`crates/div-cli`, `tools/release/skia_archives.py`). How it works and how to publish: [The finished Skia](../skia-archives.md).

**What there is.** `div new`, `div dev`, `div build` and the new `div skia` download the Skia archive that `skia-archives.lock` names for the system, check its SHA-256 and let rust-skia install it from a local file. Where that is not possible they set the project to compile Skia and say why in one line. The workflow `skia-archives` makes the archives, and `skia_archives.py lock` turns its artifacts into the lock file. `div new`, `div doctor` and builds from source check the length of the path on Windows.

**State.** The lock has no hashes: the workflow has not run and no archive is public. Until then every project compiles Skia as before, and `div` says that the archive is not published yet.

**Evidence.** All of it with local archives and a server on the same machine, through `skia_archives.py try`: a project of `div new` with the smallest template, `cargo run` for its first frame, then `div build`.

- Windows: an archive with the libraries of an earlier CI build (`tools/skia_prebuilt.py`), with Ninja, clang and Python out of `PATH`. Linux: an archive compiled there with clang 21.1.8, with Ninja and clang hidden and no network but the machine's own. On both the server saw one request, with curl's own headers only, and in the second run the script also found that the debug and the release program draw the same first frame.
- `lock` accepted the two archives, and `div-cli`'s tests pass with the lock it wrote. A wrong hash, a missing file, `FORCE_SKIA_BUILD` and `skia = "source"` each lead to the source with their reason.
- Ninja 1.13.2 takes a header's path of 259 characters and fails at 260 (`tools/framework/test_path_limit.py`), although long paths were switched on in Windows. The longest header path in Skia's build has 83 characters below Skia's folder, from the 1,051 compile commands of a Linux build. The lengths for whole projects are calculated from these two; no Skia was compiled in a folder that is too deep.

**Time from `div new` to the first frame.** Smallest template, debug build, 8 build jobs on 24 threads, all packages already downloaded, the archive from the same machine:

| Run | Windows | Linux |
| --- | --- | --- |
| 1 | 230 s | 145 s |
| 2 | 179 s | 206 s |
| 3, after the review | 235 s | 263 s |

Other builds ran on the machine during all six, so these are not clean measurements, and the systems cannot be compared by them. They are no comparison with the 8 to 16 minutes from source either, which are from CI machines.

**After review.** Repaired, each with a test or a run that failed before:

- `div` called the finished Skia ready although `SKIA_BINARIES_URL` in the environment made rust-skia link an unchecked archive from there (tried with a changed library in it), or `FORCE_SKIA_BUILD` in a configuration file above the project made it compile.
- `div doctor` in the folder of an app with its own `.cargo/config.toml`, or with other Skia features, promised a finished Skia and left out the tools that the build needs.
- `div new` refused a deep folder although `build.target-dir` or `CARGO_BUILD_TARGET_DIR` had Cargo compile near the drive's root.
- A server that accepts a connection and sends nothing held up each start for 184 seconds, now 21.
- `check_cli_template.py` stopped at the `shadcn` template.

**Gaps.**

- Plain `cargo` in a fresh clone stops until `div skia`, `div dev` or `div build` ran once on that machine.
- Cargo still downloads Skia's sources with rust-skia, about 850 MB.
- The Windows archive was not made by the new workflow, and none of the changed workflows has run.
- Not measured: whether an app with the archive and one with a Skia compiled by another clang version draw the same pixels; Ninja with long paths switched off; folder names outside ASCII.
