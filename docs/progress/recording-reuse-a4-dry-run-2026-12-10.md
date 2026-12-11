# RFC 0006 A4 PR 1: recording reuse, the dry run (10 December 2026)

Step 7 of [RFC 0006](../alpha/rfcs/0006-rendering-pipeline.md), first of two
PRs. Branch `pipeline/a4-dirty-tracking`, SVG lane, on `main` `28e5471`
(after #176, A3). The dry runs below were measured on earlier bases, named
in each column; the tests and the gate run on this one.
`div-paint`, `div-engine` and `pixel-compare` are engine-track code; the
engine track reviews the change-tracking hooks in `div-engine`.

This PR reuses nothing. Every frame is recorded fresh. With the dry run on,
the recording also decides which fragment recordings the previous frame's
could have replaced, and checks each of those against its fresh recording.
PR 2 turns reuse on, with a whole-recording `Verify` mode in the same PR.

## What changed

- **Change tracking** (`div-engine`).
  - `mark_dirty(class)` now also notes a change that is not attributed to a
    node. `mark_dirty_node(class, node)` notes a change of one node.
  - Attributed sites: `set_property`, `remove_property`,
    `set_renderer_style`, the cascade (one node per changed style),
    animation sampling and scrolling.
  - Every other site, and every direct write of the visual dirty flags,
    stays unattributed. So does a frame whose change list is empty.
  - A `Subtree` change is structural.
  - Accessibility-only changes do not count, as they never cause a paint.
- **Dry run** (`div-paint/src/recording_reuse.rs`). An interval is the run of
  program operations from a fragment's `EnterOwner` to its `ExitOwner`. A
  recording in `RecordingReuseMode::DryRun` keeps every interval of its
  program capture: the document canvas, then the viewport's nested content
  layer.
- **The decision.** In the next frame, a fragment's kept interval could
  replace it only if all of these hold:
  - the frame is not a full frame: there is a kept recording, the layout
    generation, viewport and raster configuration are unchanged, every
    change is attributed and none is structural, and the kept recording
    escaped nothing;
  - the fragment has a node (anonymous fragments are always refused);
  - no changed node is that node, one of its ancestors or one of its
    descendants;
  - a kept interval exists with the same owner and occurrence;
  - no opacity group is waiting to fold its draw, at entry or exit;
  - the state at entry is equal: the device matrix, the observer's clip and
    layer state, the save depth, the fragment's paint offset, the painter's
    walk state, and the canvas's opacity and LCD text state;
  - the kept interval changed no walk state, apart from appending to the
    content background log, escaped nothing, and holds only operations the
    check compares exactly.
- **What is not compared exactly in this step:**
  - paints with a shader, filter, mask filter, path effect or non-mode
    blender;
  - nested pictures;
  - text blobs without a registered content fingerprint.

  Intervals holding them are refused.
- **The check.** After the frame, each interval that would have been reused
  is compared with its fresh recording:
  - operations, operand by operand, bit for bit;
  - draws by geometry and paint;
  - images by id, or by pixels and image info;
  - text blobs by A1's content fingerprint;
  - the content background entries it appended, in order, bit for bit.

  Any difference is a mismatch, and damage-coverage fails on it.
- **Background log** (ruling of 10 December). The entries a fragment
  appends to the painter's content background log are part of its
  recording, not a side effect.
  - The entry state does not include the log's contents.
  - Any change to the log other than an append refuses the interval.
  - Painting reads the log only once the fragments inside it are done.
    `BackgroundRecordingScope::annotations` asserts this, and a test
    checks that a read during the walk panics.
- **damage-coverage** runs the dry run by default (`--reuse off` turns it
  off). It prints each mismatch as a `REUSE` line, and adds reuse counts
  per mutation and in total.
- **Leaf pass** (damage-coverage). The existing mutations change shallow
  nodes too, which leaves the dry run few intervals to decide on. Each
  fixture is now also built a second time, and paint-only mutations
  (background color, color, opacity 0.5 then 0.75) change three of its
  leaf elements: elements whose children are all text. The `leaf/` rows
  report them. The first sequence is unchanged.
- **RFC 0006** is amended: layout does not diff fragments.

**Mode `Off`, the default, records as before.** It runs the same walk with
the same hooks. The hooks only act while a dry-run session is open.

## Public items

All are `#[doc(hidden)]`, and each one's doc comment says it is not stable
API:
- `div_paint`: `RecordingReuseMode`, `RecordingChanges`,
  `FullRecordReason`, `ReuseRefusal`, `NotComparable`, `ReuseMismatch`,
  `RecordingReuseReport`, `RecordingReuse`, `record_fragment_with_reuse`;
- `div_engine::Engine`: `set_recording_reuse_mode`,
  `recording_reuse_report`, `take_recording_reuse_report`.

No dependency changes.

## Verification

All on Linux (WSL), offline: inside `unshare --net` with only `lo`, with
`CARGO_NET_OFFLINE` and the pinned `SKIA_SOURCE_DIR`. Skia was not rebuilt.

| Check | Result |
| --- | --- |
| `cargo test -p div-paint --test recording_reuse` | 5 passed |
| `cargo test -p div-paint --lib recording_reuse` and `background_log` | 5 passed, including the panic on a read during the walk |
| `cargo test -p div-paint`, `-p div-engine` (all) | div-paint 1,299 passed, div-engine 598 passed, 0 failed (at `5f17a0c`, the code commit on `28e5471`) |
| rustfmt per file (14 files) | all exit 0 |

**The unit tests** build twelve block boxes, each its own stacking context,
with and without a scrolling root (the nested content layer), at 1x and
2x. They check four things:
- **Unchanged siblings:** recolouring box 5 and naming it leaves 11 of 11
  other boxes reusable, with no mismatch. A rasterized check shows that
  the recolour changes the frame.
- **Negative control:** recolouring box 5 but naming box 9, as a missed
  invalidation would, reports exactly one mismatch, on box 5.
- **Full frames:** a new layout generation and an unattributed change
  each record in full.
- **Mode `Off`** keeps nothing.

**Dry runs on fixture groups.** These are debug builds of `pixel_compare
damage-coverage --filter <group>` at the default profile (1x), not the
gate. In every run, the existing checks report 0 uncovered pixels and 0
partial frames unequal to the full raster. "Reused" counts the intervals
the dry run decided could be reused, each of which it compared with its
fresh recording.

| Group | Before the annotation rule and the anonymous fix (`1b33c87`) | After, without the leaf pass (`1b33c87`) | After, with the leaf pass (`a1acb57`) |
| --- | --- | --- | --- |
| `sp13/vertical_align` | 112 steps; 8 of 288 reused, 0 mismatches | 112 steps; 0 of 304, 0 mismatches | 144 steps; 0 of 528, 0 mismatches |
| `wpt/css_display` | 1,218 steps; 99 of 10,824, 0 mismatches | 1,218 steps; 0 of 11,009, 0 mismatches | 1,566 steps; 202 of 16,942, 0 mismatches |
| `wpt/css_position` | 2,856 steps; 314 of 49,526, 12 mismatches | 2,856 steps; 4 of 50,248, 0 mismatches | 3,672 steps; 638 of 80,624, 0 mismatches |

On this PR's base, with A3's presenting check, `sp13/vertical_align` and
`wpt/css_display` give the same reuse counts as the last column, with 0
presented buffers unequal to the full raster.

The leaf rows alone, reused of decided:

| Group | `leaf/background-color` | `leaf/color` | `leaf/opacity` | `leaf/opacity-again` |
| --- | --- | --- | --- | --- |
| `wpt/css_display` (87 steps each) | 97 of 1,331 | 97 of 1,370 | 4 of 1,616 | 4 of 1,616 |
| `wpt/css_position` (204 steps each) | 231 of 7,194 | 231 of 7,402 | 86 of 7,890 | 86 of 7,890 |

The first refusals, with the leaf pass:

| Group | Changed node | Anonymous | Entry state | Paint effect |
| --- | --- | --- | --- | --- |
| `wpt/css_display` | 11,304 | 3,400 | 2,020 | 16 |
| `wpt/css_position` | 48,921 | 16,824 | 14,241 | 0 |

**Reading the dry runs:**
- **The 12 mismatches show the gate working.** They are anonymous text-run
  fragments (`NodeId::NONE`), which the first decision rule wrongly
  treated as unchanged. The fix refuses every anonymous fragment.
- **The "before" counts include that bug:** most of their reusable
  intervals were anonymous wrappers.
- **Without the leaf pass, the gate decides on few intervals.**
  damage-coverage mutates the first, middle and last element in document
  order, and under the subtree rule a change near the root blocks most
  of the page. That is a limit of the evidence, not a pass.
- **The leaf pass raises the compared reuses** from 4 to 638 on
  `css_position` and from 0 to 202 on `css_display`. Most intervals are
  still refused, for three measured reasons:
  - the changed leaves' ancestors;
  - anonymous text fragments;
  - a changed entry state. All of these come from the leaf pass (the
    run without it has none), and the opacity rows reuse least. That fits
    the entry state including the clip and layer state built up before
    the fragment, which a new layer changes for later siblings, but the
    cause of each refusal was not measured.

  PR 2 must raise the share of intervals the gate decides on before it
  turns reuse on. This PR does not claim that it is enough.
- **The annotation rule shows only in the unit test** here: under the
  strict rule, 0 of 11 unchanged boxes were reusable (every one paints a
  background); with the rule, 11 of 11.

## Not yet done (before this PR merges)

- **The full gate:** damage-coverage, release, all 100,898 steps per scale
  at 1x and 2x, on Linux and Windows, under the census lock.
- **The D4 census and coverage pair.** It must show 0 deltas.

Both go through the kit-hash routine with the orchestrator before
anything is queued.

No frame cost is reported: this PR reuses nothing, and `Off` is the
default. `measure_frame_cost` before and after comes with PR 2.

## Sources

Our own code, written from RFC 0006 and A1's chunk design. It reuses
this repository's program capture, damage observer and blob fingerprints.
No third-party code or dependency was added.
