# `Path2D` in `div-canvas`, 24 November 2026

RFC 0008 §7 step 4 (C3): `Path2D` objects, without the string constructor.
This is local work. It is not pushed while the notice decision is pending.

## What changed

- `Path2D` (`src/path2d.rs`): `new Path2D()`, `new Path2D(path)`, every
  `CanvasPath` method through `Path2D::path()`, and `addPath(path,
  transform)`.
- `new Path2D(path)` copies the source's current path into the general form
  only, as `CanvasPath(const Path&)` does. A copied single line is stroked as
  a path, not with `drawLine`, and a copied arc is not drawn with `drawArc`.
- `addPath` validates and fixes up its `DOMMatrix2DInit`: an absent member
  takes its alias or the identity value, and aliases that disagree
  (`SameValueZero`) throw a `TypeError`. This rests on black-box Chromium
  traces only (see Sources). A non-finite entry adds nothing. The path is appended
  with `SkPathBuilder::addPath` in append mode, after the fast forms are
  materialized. A path may add itself.
- The context's `fill`, `stroke`, `clip`, `isPointInPath` and
  `isPointInStroke` take a `Path2D` (`src/context/path2d_methods.rs`). Each
  runs the default path's code on the `Path2D`'s path, in the current user
  space, including the single-line and single-arc fast forms.
- `CanvasError::Type` (`TypeError`) is new. `CanvasPath` gains two
  crate-private methods: `from_sk_path` and `add_path`.
- The trace format gains `path2d` lines and `{"path2d": name}` arguments
  (`src/trace/path2d.rs`). `tools/canvas/capture_canvas_traces.py` replays
  them in Chromium.

New public items in `div-canvas`: `Path2D`, `DomMatrix2DInit`,
`CanvasError::Type`, and five context methods: `fill_path2d`,
`stroke_path2d`, `clip_path2d`, `is_point_in_path2d` and
`is_point_in_stroke_path2d`.

## Not covered

`new Path2D(string)` needs SVG path-data parsing. Div's parser is
`div_svg::PathData`, and `div-canvas` does not depend on `div-svg`. Adding
that dependency is a new crate edge, which waits for the owner's decision.
No trace uses the string form.

## Sources

Every Blink file was read only after its licence was checked. The checks are
recorded in `SOURCES.txt` of the 15 November canvas tarball fetch, which
classified each file from its leading comment block. `head -n 30` was run
again, alone, on `path_2d.{h,cc}`, `canvas_path.h` and `path_builder.h`. No
new file was fetched.

- `modules/canvas/canvas2d/path_2d.h` (Adobe BSD) and `path_2d.cc`
  (Chromium BSD): the constructors and `addPath`.
- `modules/canvas/canvas2d/canvas_path.h` (Apple and Adobe BSD): `GetPath`,
  `GetModifiablePath` and the `CanvasPath(const Path&)` constructor.
- `platform/geometry/path_builder.cc` (Chromium BSD): `AddPath`.
- `modules/canvas/canvas2d/canvas_2d_recorder_context.cc` (Chromium BSD):
  the `Path2D` overloads.
- `DOMMatrixReadOnly::fromMatrix2D` was not read, and no copy of the
  Geometry Interfaces specification is in `out\` or was fetched (spec
  fetches wait for the owner). The `DOMMatrix2DInit` fixup rests on the
  black-box `path2d-add-path` trace: absent members, aliases that agree, a
  `NaN` pair, a `0` and `-0` pair, aliases that disagree (`TypeError`) and
  non-finite entries.

The notice rows for `path_2d.{h,cc}` and the new context file are in a
separate local commit, held until the owner decides on new notice work.

## Verification

Four new traces add 5 canvases and 25 observations: `path2d-draw`,
`path2d-add-path`, `path2d-hit-clip` and `path2d-errors`. Both captures, Linux
and Windows, left every earlier trace's entry unchanged. The Windows oracle
is a local headless capture on the Intel machine (fingerprint
`5fc0454d9f4c2325`, `chrome.exe` sha256 `5a261cd9…8505`). Its 5 `Path2D`
canvases and 25 observations are byte-identical to Linux.

| Platform | Canvases exact | Observations exact |
| --- | --- | --- |
| Linux, local (Intel) | 181 of 182 | 406 of 406 |
| Windows, local (Intel) | 182 of 182 | 406 of 406 |

On Linux, the canvas left is the existing known gap
`text-transform-composite.c`, which is listed for Linux only. The
corpus on `main` at 59d4b202 plus these traces is 51 traces, 182 canvases and
406 observations.

```bash
cargo test -p div-canvas
```

The Windows run (25 November 2026, at `bd8605a`) used the VS 18 Build Tools
(MSVC 14.52.37025, Windows SDK 10.0.26100.0, not CI's 14.44), clang 23.1.3
and rustc 1.94.1, with Skia built from source with `main`'s windows-msvc
`SKIA_GN_ARGS` from `ci.yml`, ending in `/clang:-ffp-contract=off`. The
flag is in the build's `args.gn` and `obj/hsw.ninja`. The Linux figures were
measured before #142 (Linux Skia at `-O2`) and are measured again after a
rebase onto it.
