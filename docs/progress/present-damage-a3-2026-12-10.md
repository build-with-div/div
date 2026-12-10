# RFC 0006 A3 step 1: present with damage (10 December 2026)

Tier 0 item 0.7, step 5 of [RFC 0006](../alpha/rfcs/0006-rendering-pipeline.md),
first part. Branch `pipeline/a3-present-damage`, SVG lane. `div-paint` and
`div-compositor` are engine-track crates; the `div-platform` and `divui`
changes are for the framework track's review.

**Measured code.** Every measurement below was taken at `59144c9` on `main`
`758eafe1`. The commits after it add tests, CI steps and one doc comment
(`SoftwareFrame::damage`) only:

| Commit (before / after rebase) | Change |
| --- | --- |
| `7fbc612` / `bea9169` | T3: simulate presenting only the damage (test), and the doc comment |
| `9355313` / `72e98e5` | T2: test the real present code on real surfaces (ignored test) |
| `1dc7f99` / `94584f1` | T2: each run declares the cases it must cover (test) |
| `86aa23e` / `75c8621` | CI: run T2 on Win32, X11 and headless Wayland |

**Rebase onto `main` `3071937`.** That adds only #173 (lockfile updates for
serde_json, pin-project-lite and serde). The code range has the same patch ID
before and after (`git diff | git patch-id --stable`: `e1f4534284db` for
`758eafe1..59144c9` and `3071937..d547805`), and so does the whole branch
(`e75655ef5035`), so the measurements carry. They were measured without
#173's lockfile changes.

## What changed

- **Damage from the compositor** (`div-compositor`). `SoftwareCompositor`
  keeps the physical rects of the frame it last returned whose pixels can
  differ from the frame before it: the rects it read back after a partial
  raster, none for a frame reused for an unchanged scene, and `None`
  (any pixel) after the first frame, a full raster, a failed render or a
  change of size or raster configuration. `last_render_damage` returns them.
- **Viewport controls** (`div-paint/src/partial_raster.rs`). With viewport
  controls, A2 read the whole frame back. It now reads back the tiles
  rastered again plus the damage, which covers every pixel where the
  controls changed (A1's guarantee). The A2 gate below checks the result
  byte for byte.
- **`divui`** passes the compositor's damage with each `SoftwareFrame`.
- **Software present** (`div-platform`). The presenter still copies the
  whole frame into its buffer every time, so the buffer's age does not
  matter. On Win32 and Wayland it tells the window system only the damage
  (`softbuffer`'s `present_with_damage`), and only when the frame on screen
  is the one this presenter presented last, at the same size
  (`DamageHistory`, which keeps one frame). Otherwise it presents the whole
  buffer. That covers a frame without damage, a size change, and a frame
  rendered but never presented, after which the history is dropped. X11
  always presents the whole buffer: without a compositing manager, a window
  loses the pixels of a region another window uncovers, and that redraw
  cannot be told from Div's own.
- **OpenGL** is unchanged from `main`: it uploads the whole frame. When
  `Auto` falls back from OpenGL to software, the new software presenter
  starts with an empty history, so its first frame is a full present.

The RFC also lists copying only the damaged rects into the buffer and one
`TexSubImage2D` per rect for OpenGL. Neither is in this step.

## Public API

Approved by the user on 29 November 2026.

| Item | Crate | Note |
| --- | --- | --- |
| `DamageRect { x, y, width, height }` | `div-platform` | New, public |
| `SoftwareFrame::damage: Option<Vec<DamageRect>>` | `div-platform` | New public field; code that builds a `SoftwareFrame` literal must set it (breaking) |
| `SoftwareCompositor::last_render_damage` | `div-compositor` | `#[doc(hidden)]`, crosses crates only |

## Verification

| Check | Commit | Result |
| --- | --- | --- |
| Damage, partial raster and present gate, Linux, 1x and 2x | `59144c9` on `758eafe1` | Pass. 100,898 steps per scale: 0 with uncovered pixels, 0 with a partial frame unequal to the full raster, 0 with a presented buffer unequal to the full raster, 522 full-viewport, 0 fixture errors, 2 known aborts |
| The same gate, Windows, 1x and 2x | `59144c9` | Pass, the same counts, 2 known aborts |
| Census, all four profiles | `758eafe1` to `59144c9` | 16,297 of 23,728 exact on both sides, 0 errors. All 23,728 Chromium images identical; 0 tests with a changed Div result |
| CSS Grid coverage, all four profiles | `758eafe1` to `59144c9` | 1,473 of 4,204 exact on both sides. The same 156 error rows on both, 0 error changes, 0 tests changed, identical id lists |
| Linux `div-compositor`, `div-paint`, `div-engine`'s `partial_raster`, `div-platform` (lib, `linux`), `divui` (lib and `present_damage`) | `59144c9` | 1,456 passed, 0 failed, 0 ignored (33 targets); `pixel-compare` and `div-platform` test targets check |
| Windows `div-platform` (lib, `windows`), `divui` (lib and `present_damage`) | `59144c9` | 165 passed, 0 failed |
| T3 simulation, the `div-platform` damage tests, Linux | `7fbc612` | 9 passed |
| T2 builds with no warnings on Linux and Windows; ignored in default runs | `1dc7f99` | Pass |
| v0.2 contract check | `7fbc612` | 5,731 of 5,731 historical passes, 0 drift |
| T2 on real surfaces | this PR's CI | See below |

**The gate.** `pixel_compare damage-coverage`, A2's gate, now also presents
each retained frame by its damage. It copies only the damage into a buffer
holding the previous presented frame, as a window system that keeps the
window's pixels shows it, and requires the result to equal the full raster
in every byte. The first frame and every frame whose damage is unknown are
presented whole. 100,872 of 100,898 steps per scale are presented by their
damage only. Over all steps, the copied rects add up to 36.7% of the
viewport's area at 1x and 32.0% at 2x. At
`59144c9` both logs are byte-identical to the logs of the earlier A3 design
at `2195c75` (27 November): Linux `6c28f89b…`, Windows `40e874b7…`.

**Known aborts.** The two `grid-definition_grid-support-named-grid-lines`
references (`-002-ref`, `-003-ref`) abort at both scales on both platforms,
as in A1 and A2 (exit -6 on Linux, `0xC0000409` on Windows). They come from
the engine-owned overflow A1 recorded.

**T3** (`div-platform/src/damage.rs`, tests). A deterministic simulation,
8 seeds of 2,000 steps, drives a model application through the software
presenter's copy and present choice onto a simulated screen that keeps a
window's pixels. It covers random changes, damage past the frame's edge,
frames without damage, size changes and frames rendered but never
presented. Every frame shows exactly. A control that presents in part
without the history is caught.

**T2** (`div-platform/src/present_tests.rs`, one ignored test that opens
windows). It drives `WindowState::redraw` and the private present functions
on a real event loop:

- `software`: whatever the buffer held, it holds the whole frame after the
  present. After each present the next buffer is read back at its age, and
  must equal the frame presented that many presents ago (softbuffer's `age`
  contract): age 1 with one buffer, as on Win32 and X11, and 2 with
  Wayland's pool. Where any buffer comes back at age 1, every frame must be
  read back. Otherwise every buffer whose age is within the presents so far
  is checked, and at least one must be. The case counts only then. The first
  CI run read back only at age 1 and so reported `software` missing on
  Wayland (ages 0, 2, 2, 2, 2); its full and partial choices were as
  expected.
- `opengl`: after the draw and before the swap, the back buffer equals the
  whole frame.
- `auto-runtime`: `Auto` falls back to software after a present error on
  OpenGL, and the first software frame is a full copy and a full present.
- `auto-creation`: the same, when OpenGL cannot be created.

`DIV_T2_EXPECT` names the cases a run must cover. A case that cannot run is
reported as missing with its reason, and a missing expected case fails the
run. CI runs it as follows:

- `windows-msvc`: `software,auto-creation`.
- X11 under Xvfb with Mesa: `software,opengl,auto-runtime`.
- Headless Weston: `software` and whichever `Auto` case EGL allows there.

Each run is limited to 120 seconds and each step to 20 minutes.

**Coverage gap.** Win32 OpenGL present and runtime fallback not covered in
CI (hosted runners have no OpenGL); covered on X11/Mesa.

**Builds.** Linux builds ran offline: `SKIA_SOURCE_DIR` and
`CARGO_NET_OFFLINE` inside a network namespace with only `lo`. Each Skia
build printed `STARTING OFFLINE BUILD` and no `Synchronizing` line, and
ninja ran with `-j4`. Windows builds installed Skia only from the prebuilt
archive `a31b86ba3b76-c8f597d5426024f5` by `file://`, and no build script
printed a network line. They used MSVC 14.52 from Visual Studio 18 Build
Tools. Both gates used `main`'s Skia flags.

**Census pair.** Both sides were built (the debug `pixel_compare` from
`build_renderer.py`) and measured in one run under the census lock. They
used all four profiles, 16 jobs, Chromium 147.0.7727.50, the shared oracle
cache and fidelity data `72b2e0ff6a0a`. The comparison used
`census_delta.py`, then engine's `check_stage.py pair` (`5227bf2e…`) and
`coverage_delta.py` (`85d8fb71…`), which require the same tests, the same
error rows and messages, and identical Chromium images. Binaries:
`pixel_compare` `43a5752e…` (main) and `e69d5574…` (A3).

**Evidence.** The logs are kept locally under `F:\div-out\svg`:

- the pair run, `a3-pair2-run.txt` (`0328968b…`);
- the coverage delta, `a3-pair2-coverage-delta.json` (`a4302967…`);
- both gate logs (hashes above);
- the Linux tests, `a3-tests-59144c9.log` (`4b62ee39…`);
- the Windows tests, `a3s1-win-tests.log` (`d5b35399…`).

They are not in the data repository yet.

## Cost

Not measured in this record. The windowed `frame_pacing` runs (12, approved
by the user on 29 November 2026) compare `758eafe1` with `59144c9`. They
measure frame intervals, not correctness, and are deferred to a quiet machine.
On 10 December the two binaries were built (`frame_pacing` `4059ac5a…` main,
`4ac4891e…` A3, each in its own target, Skia from the prebuilt archive), and
then three attempts stopped at the runs' idle check (CPU load before the
first run 19.2%, 17.4% and 15.2%, limit 15%), so 0 of 12 runs ran. The logs
are kept under `F:\div-out\svg`: `a3-pacing-build7-lock.log` (`98d91507…`)
and `a3-pacing-run4-lock.log`, `-run4b-` and `-run4c-` (`6ea0098c…`,
`deb4a2ba…`, `dc30f8ed…`).
RFC 0006's one-square target (under 1 ms, from 6.95 ms, A1 to A3) is a
headless figure and is not claimed here.
