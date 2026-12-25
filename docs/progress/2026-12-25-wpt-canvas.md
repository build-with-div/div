# WPT 2D canvas suite on Div (RFC 0005 step 5, Amendment 2)

25 December 2026, canvas lane. Fast mode.

**What changed.**
- `tools/wpt_script/canvas.py` compiles the 1,084 generated testharness pages of `html/canvas/element` (WPT 09d377d9). It also compiles their helper `canvas-tests.js`.
- The output goes to `tests/wpt-script/tests/canvas.rs` and `tests/canvas/*.rs`, one `#[test]` per page. The ledger is `ledgers/html--canvas--element.json`.
- Not included: 230 reftest and reference pages (T3f-3), 8 manual pages and 6 leftovers.
- Its compiler extends `codegen.Compiler`, so the other suites stay as they were. It adds `try`/`catch` without `finally` or jumps, sloppy-mode implicit globals, and constant default parameters.
- The runtime gains a canvas host (`runtime/canvas.rs`) and `setAttribute`/`getAttribute`. It also gains `toString` on primitives and on canvas objects, OrdinaryToPrimitive for plain objects, `DOMPoint`, and an empty test name meaning the default name.
- div-canvas: `reset()`. It also resolves `currentcolor` in `fillStyle`/`strokeStyle`/`shadowColor` to the canvas element's computed `color`, through divui.
- Merged in: `hsl()`/`hsla()` and the `rgb()` edge forms (`2026-12-25-css-hsl-colors.md`).

**Sources.**
- WPT is never on this PC. The pages are compiled on a GitHub runner from a sparse checkout at the Chromium 147.0.7727.50 pins, by a push-triggered workflow on the temporary branch `canvas/wpt-canvas-tmp`.
- Only generated Rust and the ledger come back from the runner.
- Chromium's result comes from the pinned `-expected.txt` baselines and `TestExpectations` lines held in the ledger. It is not a recording.

**Result.**
- Pages: 1,084. Every subtest passes on 807 of them (74.4%). The first pass, for comparison, was 484 (44.6%).
- Subtests: 1,222. 866 pass, 9 fail, 346 unsupported (each with a named reason) and 1 not run.
- All 9 failures also fail in Chromium's baselines and TestExpectations: the colour objects (4), stroke pruning (3) and `direction` (2). No failure is Div's alone.
- Merged in to get there:
  - `hsl()` colours (`2026-12-25-css-hsl-colors.md`);
  - colour styles that keep their colour space, with OKLab gradients (`2026-12-25-canvas-colorspace.md`);
  - font-relative spacing units and small caps (`2026-12-25-canvas-text-spacing-caps.md`).
- The runtime also gained `getComputedStyle` width and height, which it reads from layout only where that is exact; otherwise the subtest is unsupported.
- These match the pinned Chrome, probed headless: hex, octal and binary strings in ToNumber, and `getContext('2d', <primitive>)`.
- YAML name check (Amendment 2, point 2): `canvas.py --yaml-check`, with `tools/wpt_script/canvas_yaml.py`, which is original work. It reads the 19 YAML files with PyYAML 6.0.3 on the runner.
  - It matches the amendment's measured counts: 893 entries, 1,207 names with a page, 28 disabled names with none, 6 leftovers.
  - Negative control: with one page removed on the runner, the check names that page and fails.
  - Reference pages (`-expected.html`) are set aside rather than matched to their reftests.

**Named gaps.**
- Unsupported:
  - WPT image files: `fetch` 56, `<img>` 42, `Image` 7, `src=` 5. Fetching them needs a ruling: the runner brings back no WPT files.
  - Test fonts: `@font-face`, 47 subtests.
  - `ctx.filter`: Chrome exposes it; Div does not render filters yet.
  - `CanvasPattern.setTransform`: waits for the fix/canvas branch, which edits the pattern code.
  - Interface prototypes and `ImageData` prototype extension.
  - `OffscreenCanvas`.
  - Colour spaces and colour types: left out on purpose.
  - Block-scoped bindings in loops (the compiler).
- Not in Chrome, as probed in the pinned Chrome 147 with default flags:
  - `TextMetrics.getIndexFromOffset`, `getSelectionRects` and `getActualBoundingBox`;
  - `beginLayer` and `endLayer`;
  - `CanvasFilter`.
- The YAML check runs only in the temporary runner workflow. The `python-accountability` job has no WPT checkout.

**Verify.** Run `python C:/div-out/swarm/bin/div.py linux <task> test -p div-wpt-script --test canvas`, then `python tools/wpt_script/canvas.py --summary`. Regenerating needs the runner workflow (`.github/workflows/port-canvas-tmp.yml` on the temporary branch).

**Follow-ups.**
- The PyYAML name check (CI only).
- The per-page bitmap oracle.
- Reftests (T3f-3).
- A ruling on whether pixel data decoded from WPT images may come back from the runner as test data.
