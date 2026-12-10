# `Path2D` in `div-canvas`, 24 November 2026

RFC 0008 §7 step 4 (C3): `Path2D` objects, without the string constructor.
Its sources are ledger entries L0182 and L0183, and the notices are generated
from the ledger.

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

New public items in `div-canvas`, in full:

- `Path2D`, which derives `Clone` and `Default`, with `Path2D::new()`,
  `Path2D::from_path(&Path2D)`, `Path2D::path(&mut self) -> &mut CanvasPath`
  and `Path2D::add_path(&mut self, &Path2D, &DomMatrix2DInit) -> Result<(),
  CanvasError>`.
- `DomMatrix2DInit`, which derives `Debug`, `Clone`, `Copy`, `Default` and
  `PartialEq`, with twelve public `Option<f64>` fields: `a` to `f`, `m11`,
  `m12`, `m21`, `m22`, `m41` and `m42`. Its fixup,
  `validate_and_fixup`, is crate-private.
- `CanvasError::Type`. `CanvasError` stays exhaustive, so a `match` on it
  outside the crate needs the new arm.
- Five context methods: `fill_path2d`, `stroke_path2d`, `clip_path2d`,
  `is_point_in_path_path2d` and `is_point_in_stroke_path2d`. Each is the web
  method's name with `_path2d` added.

## Not covered

`new Path2D(string)` needs SVG path-data parsing. It is left to a separate,
later PR, which will use `div_svg`'s path-data parsing and arc conversion.
That PR adds the `div-canvas` to `div-svg` dependency and its own Chromium
traces. No trace here uses the string form.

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
- `DOMMatrixReadOnly::fromMatrix2D` was not read. No copy of the Geometry
  Interfaces specification was fetched, and a search of `out\` (four levels
  deep, for a few file names) found none. The `DOMMatrix2DInit` fixup rests on the
  black-box `path2d-add-path` trace: absent members, aliases that agree, a
  `NaN` pair, a `0` and `-0` pair, aliases that disagree (`TypeError`) and
  non-finite entries.

`licensing/ledger.toml` gains L0182 (`path_2d.cc`, BSD-3-Clause) and L0183
(`path_2d.h`, BSD-2-Clause, with its own Adobe notice in
`licensing/notices/chromium-path-2d-h.txt`), both classified by
`tools/licensing/fetch_upstream.py`. `canvas_path.h` (L0109) is now also
ported to `src/path2d.rs`, and `canvas_2d_recorder_context.cc` (L0104) to
`src/context/path2d_methods.rs`. `NOTICE` and
`crates/div-canvas/THIRD_PARTY.md` are regenerated from the ledger.

## Verification

Four new traces add 5 canvases and 25 observations: `path2d-draw`,
`path2d-add-path`, `path2d-hit-clip` and `path2d-errors`. Both captures, Linux
and Windows, left every earlier trace's entry unchanged. The Windows oracle
is a local headless capture on the Intel machine (fingerprint
`5fc0454d9f4c2325`, `chrome.exe` sha256 `5a261cd9…8505`). Its 5 `Path2D`
canvases and 25 observations are byte-identical to Linux.

| Platform | Canvases exact | Observations exact |
| --- | --- | --- |
| Linux, local (Intel), 10 December 2026 | 182 of 183 | 501 of 502 |
| Windows | from the `windows-msvc` CI job | from the same job |

The Linux run is on `main` at 9432e4d, after #144 (`measureText` of spaces)
merged. What is left are the two existing known gaps: the canvas
`text-transform-composite.c`, listed for Linux only, and the observation
`text-measure-spaces#78`, the `div-text` word-spacing gap that #144 records.
The corpus with #144 and these traces is 52 traces, 183 canvases and 502
observations.

```bash
cargo --config 'target.x86_64-unknown-linux-gnu.rustflags=[]' test --locked -p div-canvas
```

The Linux run used the Skia flags of `ci.yml`'s `rust-parity` job at this
commit, including `-O2` (#142) and the four raster defines added in #152, and
confirmed them in the build's `args.gn`. It used rustc 1.94.1 and clang
21.1.8, where CI uses clang 18. Skia was built from the rust-skia checkout
already on disk (`SKIA_SOURCE_DIR`, rust-skia's offline build) with Cargo
offline and no network access.

Earlier local results predate #142 and #152 on both platforms and are
superseded: Linux at 181 of 182 canvases and 406 of 406 observations (on
`main` before #144, also on 9 December with the current flags), and a
Windows run on 25 November at `bd8605a` (MSVC 14.52, not CI's 14.44) at 182
of 182 and 406 of 406. Windows has not been run locally with the current
flags.
