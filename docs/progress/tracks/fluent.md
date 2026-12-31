# Fluent track progress

Microsoft Fluent UI components for Div, modelled on the official
Fluent UI components for **Blazor** (`microsoft/fluentui-blazor`, MIT,
pinned at `v5.2.0`) — not the React library — recreating their look,
feel and functionality. The crate will be `crates/div-fluent`, using the
public `divui` crate only, mirroring `crates/div-components`. The
reference implementation is a pinned Blazor fixture app rendered in
Chromium under `tests/fidelity/fluent/`; icon data comes from
`microsoft/fluentui-system-icons` (MIT, pinned at `acc9fdaa`).

Themes: Light, Dark and HighContrast. No bundled font: Segoe UI with a
system-sans fallback. Primitives are all-new. All ~55 component groups
are in scope. Phases: 0 fetch tooling, 1 foundation, 2 overlays,
3 forms, 4 data, 5 charts, 6 template and docs.

## 26 December 2026 — Phase 0: GitHub upstream fetching

`tools/licensing/fetch_upstream.py` gained a `kind` on `Revision`
(`gitiles` / `github`) and two pinned GitHub revisions —
`fluentui-blazor-v5.2.0` (commit `9863c1dddaafd64ace25bf29c007dcdeac2dc28c`)
and `fluentui-system-icons-acc9fdaa` (`acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331`)
— fetched as raw bytes (no base64 `?format=TEXT`) into `out/fluent-ref/`.
Both trees carry a MIT `LICENSE`/`LICENSE.TXT`, used as the tree default
for headerless files. A root file with a dot (`LICENSE.TXT`) was
incorrectly refused by the path regex; the first segment now allows
dots. `LICENSING.md` documents the GitHub revisions.

Verification (Windows, this worktree):

- `python -m unittest tools.licensing.test_licensing.FetchTests` — 14 tests, OK.
- `python tools/licensing/fetch_upstream.py --revision fluentui-blazor-v5.2.0 --classify-only --out-dir out/fluent-ref-test LICENSE.TXT` — `classified MIT (header)`.
- `python tools/licensing/fetch_upstream.py --revision fluentui-blazor-v5.2.0 --classify-only --out-dir out/fluent-ref-test src/Core/Components/Button/FluentButton.razor` — `classified MIT (tree)`.
- `python tools/licensing/fetch_upstream.py --revision fluentui-system-icons --classify-only --out-dir out/fluent-ref-test LICENSE` — `classified MIT (header)`.

Remains: no `div-fluent` code yet (Phase 1). The `docs/progress/tracks/README.md`
track list still needs the `fluent.md` entry from the setup track.
