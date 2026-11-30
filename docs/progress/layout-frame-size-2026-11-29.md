# `Fragment` shares its inherited style, 29 November 2026

`div_layout::Fragment` held its inherited style inline, as an
`Option<ComputedStyle>`. It now holds an `Option<Arc<ComputedStyle>>`. A
new test lays out a small tree on a thread with an 896 KiB stack.

There are two commits on `main` `b5556120`. `40d754a` has the code and
tests. `3a7779c` is directly on top of it and changes only comments. Each
result below names the commit it was measured at. The `40d754a` results
are history: they were not repeated for `3a7779c`. CI's machines were not
tested. These results make no claim about the cause of #163's
`windows-msvc` failure, or about later CI runs.

## Change

| Change | Owner | Source |
| --- | --- | --- |
| `Fragment::inherited_style` is now `Option<Arc<ComputedStyle>>`. Writers wrap the style they already cloned, and readers borrow through the `Arc`. Layout and paint results are meant to be unchanged; the census and coverage pair below checks that | `div-layout`, `div-paint` | `crates/div-layout/src/fragment.rs`, `crates/div-layout/src/inline/algorithm.rs`, `crates/div-layout/src/layout_context.rs`, `crates/div-paint/src/painter.rs` |
| A stack guard. It lays out a small tree on a thread with an 896 KiB stack. An overflow aborts the whole test binary | test | `crates/div-engine/tests/layout_stack_budget.rs` (new) |
| Existing tests follow the new type | test | `crates/div-engine/tests/retained_scene_metadata.rs`, `crates/div-layout/tests/sp11_round3_fix_tests.rs`, `crates/div-paint/tests/text_paint_tests.rs` |

No stack is made larger: there is no linker `/STACK` option, no `editbin`
step in a build, and no thread with a bigger stack. `editbin` was used
only on the measurement copies described below. The guard's thread has a
smaller stack than a 1 MiB main thread. There is no recorded basis for
the 128 KiB margin below 1 MiB.

**The guard does not reproduce the `tasks` app.** Its names, `tasks_tree`
and `tasks_layout_fits_a_windows_main_thread_stack`, do not show that it
does, or that it runs on a Windows main thread. It calls
`Engine::update()` directly, without a window, on its own thread. Its
tree differs from the example's in these ways:

- **Order:** `p`, `button`, `p`, `p`, `button`. The example has `p`, `p`,
  `button`, `p`, `button`.
- **Button padding:** 6px on every side, not `6px 14px`.
- **Text:** fixed text in Div's test fonts, not live text in `sans-serif`.

## Public API: a breaking change

`Fragment::inherited_style` is a public field, so this breaks code that
reads or writes it as `Option<ComputedStyle>`. The user approved this type
change (option A) on 29 November 2026, relayed by the parent session.

- `Fragment` can be reached through `div_layout::Fragment`,
  `div_compositor::SceneSnapshot::fragments()`, and
  `div_engine::Engine::update()` and `scene()`.
- `divui` and `div-ffi` do not expose it. The doc-hidden
  `Document::from_shared_engine` accepts an `Engine` but returns no scene.
- To migrate, read with `as_deref()` and write with
  `Some(Arc::new(style))`.

## Corrections to `40d754a`

`40d754a` stays as it was measured. `3a7779c` corrects its comments, and
its message corrects `40d754a`'s:

- `40d754a`'s message says each `Fragment` was "about 4 KB". The only
  figure behind that came from #163's build, `b76f6f87`. The probes below
  do not support it, so do not use it as evidence.
- `40d754a`'s message, its guard comment and its note on
  `inherited_style` also say which code used the stack and what was being
  laid out when it overflowed. Those details came from an analysis of
  `b76f6f87`. The guard, the probes and the crash runs do not support
  them. This record gives no other cause.
- The guard's comment said it built the same tree as `tasks`. It does not.

## Historical stack probes

These results are history. `3a7779c` was not measured, and CI does not
repeat these measurements. Each probe ran a debug build of `tasks` with
`DIV_BACKEND=software` and `DIV_SMOKE_EXIT=1`. It read the main thread's
`StackBase` minus `StackLimit` in WinDbg at `ntdll!RtlExitUserProcess`.
All figures are in bytes. **Every probe used a copy whose reserve
`editbin` had set to 2,097,152 bytes. That was only for measurement.** No
shipped binary or CI step uses it. Each copy's header was checked.

| Build | Commit | Reserve | Five peaks | Distance from 1 MiB to the highest measured peak |
| --- | --- | --- | --- | --- |
| Executable saved on 27 November, labelled `main` | **commit unconfirmed** | 2,097,152 | 1,019,904; 1,019,904; 1,019,904; 1,019,904; 1,024,000 | 24,576 |
| `main` + `var()` (#163, unmerged) | `b76f6f87` | 2,097,152 | 1,024,000; 1,024,000; 1,024,000; 1,024,000; 1,024,000 | 24,576 |
| This change's code | `40d754a` | 2,097,152 | 634,880; 638,976; 634,880; 634,880; 638,976 | 409,600 |
| Local test merge of `40d754a` with unmerged #163 | `788a183`, not pushed | 2,097,152 | 634,880; 634,880; 634,880; 638,976; 638,976 | 409,600 |

- **The first row is not a `b5556120` result.** Only its folder name says
  `b5556120`, and no separate record confirms its commit. Do not compare
  it with the other rows as if it were `main` at that commit.
- **Distance** is 1,048,576 minus the highest of the five peaks. Not all
  of it was usable at 1 MiB.
- **What a peak includes:** the stack the main thread had committed by
  process exit, in whole 4 KiB pages, whatever code used it.
- **What it leaves out:** the guard pages below that point, the rest of
  the reserve, and anything these runs did not reach. It does not say
  which functions used the stack.
- **The probes do not explain the crash rates below, and do not show how
  much stack `var()` adds.** Peaks can vary by one page between runs.
- **`788a183` is only the `40d754a` local test merge with unmerged #163.**
  It is not a final merge or merged `var()`, and it does not clear #163.

**What links each executable to its commit:**

- `40d754a` and `788a183` were built on 29 November by the same script,
  which refuses to run unless the checkout is at the named commit.
- `b76f6f87` was built on 27 November by an older script that has the
  commit written into it and stops if the checkout is not at it. The saved
  executable, log and `.pdb` have matching names and dates, and the
  executable and `.pdb` match each other. That does not prove which run of
  the script built this executable.
- Nothing confirms the commit of the 27 November `main` executable.
- `b76f6f87`'s saved executable already had a 1,280 KB reserve. The
  origin of that reserve is unknown.

## Historical crash runs at 1 MiB

These runs are separate from the probes, and no debugger was attached.
Each one ran `tasks` with `DIV_BACKEND=software` and `DIV_SMOKE_EXIT=1`,
and without `RUST_MIN_STACK`. The reserve was 1,048,576 bytes every time.
A crash is exit code `0xC000041D`. `3a7779c` was not measured.

| Build | Commit | Executable (start of SHA-256) | Crashes |
| --- | --- | --- | --- |
| Executable saved on 27 November, labelled `main` | **commit unconfirmed** | `A8ACD45087EC`, unmodified | 6 of 20: 3 of 10 in a plain shell and 3 of 10 in the smoke build's environment. Three single runs before those exited 0 |
| `main` + `var()` (#163, unmerged) | `b76f6f87` | `055F793CB6F8`, **a measurement copy set to 1 MiB with `editbin`**, from a saved executable with a 1,280 KB reserve (`3CE7E1ECC5DE`) | 20 of 20: 10 in each environment |
| This change's code | `40d754a` | `E05CD6C86041`, unmodified | 0 of 10, in the smoke build's environment. One earlier run in a plain shell exited 0 |
| Local test merge of `40d754a` with unmerged #163 | `788a183`, not pushed | `179A2DA567F7`, unmodified | 0 of 10, in the smoke build's environment. One earlier run in a plain shell exited 0 |

- In each group that crashed, the last failed run checked logged "thread
  'main' has overflowed its stack".
- **Neither 0-of-10 result proves that a crash cannot happen.** The
  `788a183` result does not clear #163.
- The crash rates do not show how much stack `var()` adds.

## Historical suites and smoke runs

None of these ran at `3a7779c`. Each names its commit, except the 27
November smoke run labelled `main`, whose commit is unconfirmed:

- **Windows suites at `40d754a`** (`div-layout`, `div-paint`,
  `div-compositor`, `div-engine` and `divui`): 8,247 passed, 0 failed, 17
  ignored.
- **Linux (WSL) suites at `40d754a`**, same crates: 8,250 passed, 0
  failed, 12 ignored. All 8 changed Rust files were clean under rustfmt.
- The guard passed in both. **Both suite builds rebuilt Skia. Why they
  did, and whether either used the network, is unknown.**
- **Win32 smoke build at the default stack:** at `40d754a` and at
  `788a183`, the debug build succeeded and all 7 binaries (`hello`,
  `multi-window`, `tasks`, `clipboard`, `dialogs`, `menus` and `fetch`)
  exited 0. The rest of CI's Windows smoke step was not run. On 27
  November, `tasks` failed in the smoke run labelled `main` (**commit
  unconfirmed**) and in the one labelled `b76f6f87`. Both logs have
  "thread 'main' has overflowed its stack".
- **An earlier census and coverage pair at `40d754a`** is also history. It
  is not evidence for `3a7779c`, and the new pair reused none of its
  results. Its `-zoom` pass reused the exact and different results from
  its first pass, so it was not a separate measurement. It is unknown
  whether its 117 failed coverage tests ran again.

## Verification of `3a7779c`

| Check | Result |
| --- | --- |
| rustfmt, locally | Run once in `unshare -rn`, on the two files that `3a7779c` changes: 2 checked, 0 not clean. This does not prove that the run used no network. CI's format check is below |
| Generator checks, locally | Run once in `unshare -rn`, in a new clone of `3a7779c`: `fidelity_data.py verify` (30,651 files match data `9a83f98`) and six checks all returned 0: `check_skia_flags.py`, `check_platform_scoped_tests.py`, `generate_v02_contract.py --check`, `generate_properties.py --check`, `generate_ffi.py --check` and `restore_frozen_openui_archive.py --check`. Log SHA-256 `f8c9bddb…`. This does not show that the run used no network |
| Generator checks not run locally at this head | `generate_control_keyboard_cases.py` and `generate_form_owner_cases.py` need `clang-format` 18. These count as passed only once CI passes on the final head, with 18.1.8 confirmed in its logs. Also left to CI: `generate_renderer_contract.py`, the `sp13r`, `sp17`, `sp18` and `sp20` closures, `port_coverage_area.py`, `audit.py`, `check_cli_template.py`, `wpt_script/codegen.py` and `wpt_script/ledger.py` |
| Stack guard, suites and Windows smoke step | Not run for this head when this record was written. Before the PR is queued, CI must run them on its head, and its logs must show that the guard ran and passed on both Linux and Windows |
| CI format check | Not run when this record was written. It must pass on the PR head before the PR is queued |
| Census and CSS Grid coverage pair, `3a7779c` against `b5556120` | No test changed on either suite, and D4 reports no changed Div images, gains or losses. The expanded census has 16,297 of 23,728 exact on both sides. CSS Grid coverage has 1,473 of 4,204 exact and 156 failures on both sides. All four profiles ran, in WSL. Evidence: `div-fidelity-data` `72b2e0ff`, `archive/docs/progress/evidence/layout-frame-size-div-{census,coverage}-v1.json` and `layout-frame-size-div-pair-v1-sources.json`. See the counts and limits below |
| Merge check against `main` and queued PRs | Not run when this record was written. It must be run against the current `main` and the queued PRs before the PR is queued |
| Freeze and existing comments | None of the 8 code and test files is frozen or off limits under the licence-rewrite freeze. A word search found no mention of Blink, Chromium, other upstream projects or licences on any added or removed line in them. It would miss a comment that gives only an upstream symbol's name. **This is not a source review.** Whether anyone read upstream source for this change is unknown, so this record does not claim that nobody did |

### The pair and its limits

Both sides have the same counts. No saved result was reused on either
side. Every result with a Chromium source label says `cache`, so no
Chrome capture was found. Failed tests have no label.

| Suite | New | Reused | Failed | Total | Exact | Different |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Expanded census | 23,728 | 0 | 0 | 23,728 | 16,297 | 7,431 |
| CSS Grid coverage | 4,048 | 0 | 156 | 4,204 | 1,473 | 2,575 |

Exact, different and failed, the same on both sides:

| Profile | Expanded census | CSS Grid coverage |
| --- | ---: | ---: |
| `legacy-800x600@1` | 5,893 / 39 / 0 | 579 / 433 / 39 |
| `mobile-375x667@2` | 5,156 / 776 / 0 | 494 / 518 / 39 |
| `desktop-1280x720@1.25` | 2,183 / 3,749 / 0 | 183 / 829 / 39 |
| `desktop-1920x1080@1.5` | 3,065 / 2,867 / 0 | 217 / 795 / 39 |

- **Comparison:** every test was compared by ID, status, full reason and
  every other recorded field, and none changed. That leaves out two
  fields: the result key, which includes the commit and program, and the
  Chromium source label, which is `cache` for every result that is not a
  failure. Three of the result key's other inputs match on both sides: the
  harness, the contract and the raster backend.
- **The 156 coverage failures are still failures.** They are 39 tests at
  each of the four profiles, the same on both sides. Every reason is "Div
  render failed", and their pages match. Matching reasons or pages do not
  prove the same cause.
- **Programs (SHA-256):** base
  `f6555548cbbfa83afd93a8ec7a2913b7596b9c88e02f578fe62be3b63a8cf509`,
  head
  `24a285a3688539c6aa0901c4d0c2b1f26ae70e20ef824709cd5161c0edb64b30`.
- **Review:** the engine track's read-only script repeated these checks and
  agreed. It is not independent: the same track wrote both and they read
  the same files. The parent session also made a read-only check of the
  build records. It uses the same Cargo files, so it is not independent
  evidence either.
- This covers only this pair. It does not establish qualification, the
  cause of the 156 failures, or the cause of #163's crash.

- Each suite runs once at all four profiles. Without `--profile`, the
  runner already uses all four. The `40d754a` pair also ran a second pass
  over the three real-zoom profiles. This one drops that pass, along with
  its second try at failed tests. Older PRs' pairs were not checked.
- "Div render failed" covers crashes, timeouts and missing images, and
  the runner drops stderr. A failure on both sides is still a failure.
  Matching reasons or pages do not prove the same cause. A failed test
  gets no new Chrome evidence.
- Clones, data copies, builds and the local generator checks ran in
  `unshare -rn`. It does not block Unix sockets, vsock or Windows
  programs. The census stages and the in-use check ran outside it. Cargo
  can hide the output of successful build scripts. **Neither the network
  block nor a clean log proves that nothing was downloaded.**
- A Chrome capture would only be found after its stage. Every result
  that has a label says `cache`, so none was found. Failed tests have
  no label.
- Cargo marked `skia-bindings` and `skia-safe` as reused, and the listed
  Skia files kept their size and time. That does not rule out every kind
  of rebuild.
- The check for other uses of the Cargo target folder found none before
  either build. It could not read 44 process values, and `lsof` had 142
  unreadable entries, each time. It cannot prove that nobody else used
  the folder. Other work can start between that check and the
  clean.
- What the build step's `cargo clean` covered:
  `cargo clean` was given 37 package IDs. Cargo warned that it ignored
  their versions and paths and cleaned by name in a shared target. The
  removed files aren't listed. On each side, all 15 local artifacts were
  compiled from that side's clone, and the 74 reused artifacts were all
  from non-local packages. There were 74 warnings on each side, and 117
  files were removed on each side. It is unknown what they were, whether
  they included other checkouts' output, and whether other work needed
  them. These are Cargo's own records. They do not show what was in the 74
  reused artifacts.

## Other rows in the new data pin

This change moves `fidelity-data.lock` from `9a83f981` to the data
commit that adds its three evidence files. **That also pins 32
`archive/` rows that were added to the data repository after `9a83f981`.
They are not this change's evidence, and pinning them does not approve
or clear any unmerged work.** Their evidence files were not reviewed for
this change. While this text was being drafted, a local text search by
mistake showed 11 lines from 10 local files whose names start with
`targeted-sampling-b-` or `var-div-`. Whether those files match the
pinned rows was not checked. The two searches run then may have read
other files too. Nothing from their output was used. No row pinned at
`9a83f981` was changed or removed, and the `gates` hash is the same.

There are 26 `targeted-sampling-b-*` rows, 2 `html-dialog-coverage-v1*`
rows and 4 `var-div-*` rows. No PR link is given, because the records
checked do not show one for any row. Matching filenames do not prove a
link. Those records were the [targeted sampling
record](targeted-sampling-b-2026-11-27.md), which names data commits but
no PR, and the engine track's log.

| Path | `source_commit` in `SOURCE.json` |
| --- | --- |
| `archive/docs/progress/evidence/html-dialog-coverage-v1-sources.json` | `0cb8d8d5d3c12c0db2363474cd6bcfa08af1179d` |
| `archive/docs/progress/evidence/html-dialog-coverage-v1.json` | `0cb8d8d5d3c12c0db2363474cd6bcfa08af1179d` |
| `archive/docs/progress/evidence/targeted-sampling-b-census-v1.json` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-census-v2.json` | `62c0cbac1af6faa22ce187e6031c7b518668e018` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1.json` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/frame-cost-b-1.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/frame-cost-b-2.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/frame-cost-b-3.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/frame-cost-main-1.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/frame-cost-main-2.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/frame-cost-main-3.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-b-1.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-b-2.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-b-3.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-b-4.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-b-5.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-main-1.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-main-2.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-main-3.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-main-4.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-cost-v1/p7-main-5.log` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-coverage-v1.json` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-coverage-v2.json` | `62c0cbac1af6faa22ce187e6031c7b518668e018` |
| `archive/docs/progress/evidence/targeted-sampling-b-debug-cost-v2.json` | `62c0cbac1af6faa22ce187e6031c7b518668e018` |
| `archive/docs/progress/evidence/targeted-sampling-b-pair-v1-sources.json` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-pair-v2-sources.json` | `62c0cbac1af6faa22ce187e6031c7b518668e018` |
| `archive/docs/progress/evidence/targeted-sampling-b-sampled-v1.json` | `3c5939225aea70e3bb94d42b502757888434f12d` |
| `archive/docs/progress/evidence/targeted-sampling-b-sampled-v2.json` | `62c0cbac1af6faa22ce187e6031c7b518668e018` |
| `archive/docs/progress/evidence/var-div-census-v1.json` | `f9ac1638dc7b9ea735bcfe46e9fb3cd541b6464e` |
| `archive/docs/progress/evidence/var-div-census-zoom-v1.json` | `f9ac1638dc7b9ea735bcfe46e9fb3cd541b6464e` |
| `archive/docs/progress/evidence/var-div-coverage-v1.json` | `f9ac1638dc7b9ea735bcfe46e9fb3cd541b6464e` |
| `archive/docs/progress/evidence/var-div-coverage-zoom-v1.json` | `f9ac1638dc7b9ea735bcfe46e9fb3cd541b6464e` |

## Order of the next changes

- `calc()` for sizes (0.2 PR 2, `engine/calc-sizing`) is on hold. Its
  final rebase, pair and suites wait.
- `calc()` in margins and padding waits for that PR.
- #163 (`var()`) is also on hold and stays unchanged.
- Whichever of the two goes second needs a joint `calc()` and `var()`
  review before its final runs.
