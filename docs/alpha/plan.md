# Alpha plan: parallel workstreams

Status: written on 9 November 2026 and revised after the feasibility review
below. D1–D5 are decided (D5: the name is Div); D6 (version line): `0.1.0-alpha.N`.
The states in the alpha.1 definition were last checked on 25 December 2026, and
what was added to alpha.1 after that on 29 December.
The [alpha.1 definition](#alpha1-definition-16-november-2026) was
rewritten on 16 November 2026 around the
[web platform plan](platform-plan.md); the 9 November definition is kept
below it as history.

## Goal

A batteries-included Rust framework for desktop apps. It renders natively, with
no webview and no JavaScript, and aims to look like Chromium rendering the same
HTML and CSS, compared pixel by pixel. [Status](../status.md) says how far it is.
It should have a native Rust app's startup time,
memory and CPU use, and a web framework's UI fidelity, so popular web
component libraries (shadcn/ui, Tailwind) port with little change.

We ship an **alpha soon**, iterate with users, and do not freeze the API
before we have to.

## What we had on 9 November 2026

The starting point of this plan, kept as history. For today, read the
[alpha.1 definition](#alpha1-definition-16-november-2026) and
[status](../status.md).

| Asset | State |
| --- | --- |
| Rendering engine (style, layout, paint, text, Skia) | 94.9% pixel-exact across 23,728 comparisons in 10 CSS areas. Grid measured once at 52.8% in a separate coverage suite (open-ui#88). Text, tables, transforms and others are unmeasured. |
| Chromium comparison harness | Ports WPT tests, captures pinned Chromium 147, compares pixel for pixel at four scales. This is our strongest asset: we can *prove* fidelity. |
| App authoring model | `view!` macro (JSX-like), `#[component]`, fine-grained signals and effects, `For`/`Show`, typed events (`on:click`). Inline `style:` properties only. |
| Native element API | `Document`/`Element`: tree mutation, attributes, classes (for lookup), focus, scrolling, form controls, animations and transitions. |
| Platforms | Linux: window, input, accessibility (AT-SPI), X11 and Wayland. Windows: builds and passes tests, DirectWrite text, experimental Win32 window. macOS: none. |
| C ABI | 131 exports, C and C++ consumers pass. |
| Examples | counter, todo, dashboard, accessibility, hello. |
| Alpha RFCs | RFC 0001, typed style rules (open-ui#89), and RFC 0002, CLI and app layout (open-ui#90), are merged under `docs/alpha/rfcs/`. |
| CLI | `div-cli` (binary `openui`) landed in open-ui#93: `new` writes a minimal app, `dev` rebuilds and restarts it on change, `build` packages a release into `dist/` and `doctor` checks the toolchain. A `cli-template` CI job on Linux and Windows builds the template with `div build` and with plain `cargo build` and requires identical first frames. |
| Colors (A2) | `oklch()`, `oklab()` and `color-mix()` parse and convert as Chromium 147 does, and paint no longer clamps color channels before Skia (open-ui#95): 54 of 54 swatches exact against pinned Chromium on Linux and Windows. |
| App services (B1) | Several windows on one event loop (open-ui#96), an async runtime on the UI thread and in the background (open-ui#98), clipboard text (open-ui#99), native open, save and folder dialogs (open-ui#100), and an app menu with accelerators and a native Windows bar (open-ui#101), drawn in the window where the platform has no menu bar (open-ui#103), and an HTTP client over rustls and the system roots (open-ui#105). |
| Components | The shadcn/ui reference harness and the separator (open-ui#91), and button, badge, card and label (open-ui#102), are measured with the font fixtures against shadcn/ui in pinned Chromium at the four census profiles: 16 of 192 comparisons exact, 176 different, 0 errors, measured at Open UI `916d2735` with fonts loading ([components track](../progress/tracks/components.md)). Every separator is exact. Every page with text still differs inside the text (A6), and the card and font layouts differ in column flex and grid layout, which the engine fixes in #12, #13 and #14 address. Geist, Inter and the Lucide icons are bundled (C4, open-ui#94), and the theme tokens are shadcn's own `oklch()` values. |

### Gaps that blocked porting shadcn/Tailwind then

Of this list, only tray, notifications, global shortcuts, live reload and
devtools are still open.

- No stylesheet cascade: no class or attribute selectors, no `:hover`,
  `:focus-visible`, `:active` or `[data-state=open]` styling.
- No CSS custom properties (`var(--primary)`), which shadcn theming is
  built on.
- No media queries or `prefers-color-scheme` (dark mode, responsive
  variants).
- No top layer: dialogs, popovers, dropdowns, tooltips, toasts, and no
  anchor positioning.
- No style invalidation on state change. The engine tracks hover,
  focus-visible and IME composition, but nothing restyles an element when
  that state changes.
- Two pointer-state bugs (RFC 0001). `pointerenter` and `pointerleave`
  already exist (target only, as in the DOM), but when the pointer leaves the
  window the hovered path loses hover without receiving `pointerleave`.
  `:active` matches only the pressed element, while Chromium's also covers
  its ancestors.
- Real fonts. WOFF2 fonts load since open-ui#97, but glyphs sit at a different
  height from Chromium's, so every component page with text differs (A6).
- App services: no tray, notifications or global shortcuts.
- No hot reload (the CLI's `dev` rebuilds and restarts the app), no devtools,
  and one minimal project template.

## Feasibility review (9 November 2026)

**Verdict.** The direction is feasible and much of the foundation exists. The
first alpha as originally drafted was not: it promised pixel-identical
real-font components, overlays, hot reload and 6–8 concurrent tracks, and each
of those had an unmeasured or missing prerequisite. The sections below now
use the narrower alpha.1 this review recommends.

**Well founded:**

| Claim | Evidence |
| --- | --- |
| Typed styles with CSS syntax (D1) | `view!` already validates every inline property and value at compile time (`div-macros/src/view.rs`, through `StyleProperty::from_css_name` and `div_style::parse_literal`). The emitted code still re-parses the literal at runtime, which typed values would remove. |
| Interaction state for variants | `div-engine/src/interaction.rs` tracks hover, focus-visible and IME composition, and `Document` dispatches `pointerenter` and `pointerleave`. |
| Windows at alpha.1 (D3) | The Win32 runtime (WGL or softbuffer, Unicode clipboard, UI Automation adapter) and DirectWrite text checked against Windows Chrome-for-Testing 147 landed on 21 October 2026. IME, drag and drop, UIA behavior and packaging are unverified. |
| Overlays can build on existing layout | `position: fixed` exists. |
| Disk | E: has 916 GB free. One `target` is 50 GB. |

**Not feasible as first drafted:**

1. **Pixel-identical shadcn with real fonts.** The census mostly uses Ahem.
   Real-font evidence is weaker: Chromium Linux LCD real-font comparisons are
   817/904 exact in the latest expanded census; the rejected native consumer
   trial had 73/1,200 font images exact; and an installed-font advance bug is
   open (5.9375px where Chromium places 6px). shadcn sets nearly everything in
   Geist or Inter at 14px. A new unit, A6, measures and repairs this, and the
   alpha claims *measured* fidelity per component instead of identity.
2. **Typed rules are a runtime feature as well as a macro.** State variants
   need style invalidation, `pointerleave` when the pointer leaves the
   window, `:active` on the pressed element's ancestors, and cascade order
   and specificity reproduced exactly. A1 is the largest unit and gates every
   interactive component.
3. **Tailwind v4 colors.** `oklch()` and `color-mix()` must be parsed and
   converted exactly as Chromium does (including gamut mapping), or no themed
   component can be exact. Added to A2, and landed in open-ui#95.
4. **Overlays.** There is no top layer or anchor positioning. alpha.1 keeps
   one overlay (dialog); menus, select, tooltip and toast move to alpha.2.
5. **Hot reload.** Rust has no cheap code reload. alpha.1 `dev` is a fast
   rebuild and restart; live reload of styles and markup is alpha.2.
6. **Six to eight concurrent lead sessions.**
   - One full census takes about 75 minutes with 16 jobs in WSL (31 GB of the
     host's 64 GB RAM, 24 logical cores). Only one can run at a time, so per-PR
     full census does not scale beyond one engine track.
   - Each worktree builds its own Skia and a 50 GB target directory.
   - Plan for three or four tracks at a time, a shared prebuilt Skia, focused tests per
     PR and a queued full census for engine merges.
7. **macOS from day one.** It needs Mac hardware (or hosted macOS runners) and
   a macOS Chromium oracle. Neither exists, so B4 cannot start until that is
   decided.
8. **Performance claims.** Startup, idle memory and frame time against
   GPUI and iced are unmeasured. Raster is CPU Skia; the Ganesh GPU path
   is unpromoted (408/640 focused exact). Offscreen culling is unproven:
   `div-paint/src/paint_program.rs` notes that geometry cull bounds "have
   not been proven conservative". A5 measures before the website publishes any
   benchmark.
9. **Domains and trademarks.** Availability has to be checked, then domains
   bought and organizations created.

## Decisions needed

**D1. Styling model: typed styles, CSS syntax. Decided.**
Styles are strongly typed objects, not CSS text interpreted at runtime. CSS
was designed to be downloaded, parsed and interpreted; a native framework can
check everything at compile time instead. We keep CSS's *syntax*, so web
libraries translate easily.

- **`css!` / `style!` macros** parse CSS syntax at compile time into typed
  `Style` values. An unknown property, an invalid value or a wrong unit is a
  compile error. Conflicting declarations (two values for one property in
  the same rule, a shorthand overriding a longhand) are compile-time
  warnings or errors.
- **Class names and stylesheets** (`stylesheet!`, or a build step for `.css`
  files) compile selectors and state variants into typed rules: a typed
  condition (`Hover`, `FocusVisible`, `Active`, `Disabled`,
  `Data(State::Open)`, `Media(ColorScheme::Dark)`, `Media(MinWidth(768))`,
  and so on) plus a typed style. At runtime the engine evaluates only typed
  conditions on state changes, with no string selector matching and no
  parsing. An unknown class name is a compile error.
- **Tailwind** becomes a compile-time mapping from utility class names to
  typed rules. `class="flex gap-2 hover:bg-muted data-[state=open]:..."`
  keeps working, and a typo fails the build.
- **Custom properties** become typed theme tokens. `var(--primary)` resolves
  to a token reference checked at compile time; themes (light and dark)
  are typed values, swapped at runtime.
- **Authoring tools** let designers write plain CSS and class names; the
  build compiles them to the typed objects. Dynamic values go through typed
  setters.
- **Runtime:** state changes (hover, focus, active, `data-state`, media)
  invalidate and restyle only the affected elements. This needs a new
  invalidation path and the two pointer-state fixes above.
- **Fidelity:** computed results are still checked against Chromium, so
  typed rules must reproduce CSS cascade order and specificity exactly.

**D2. Parallel working policy. Decided: per-track.** AGENTS.md now allows one
branch and one PR at a time, with no worktrees. Max parallelism needs:
- one long-lived track branch per workstream, each in its own git worktree;
- small PRs per track merged to `main` independently;
- crates and directories owned by one track;
- cross-track API changes through a one-page RFC under `docs/alpha/rfcs/`.

The website lives in its own repo; docs content stays in this repo. The policy
change needs your approval.

**D3. Alpha platforms. Decided.** Alpha.1 targets Windows and Linux on x64
and ARM64 and macOS on Apple Silicon. Each needs a tested native CLI and
Skia download. [RFC 0027](rfcs/0027-registry-distribution.md) describes
the distribution checks. See [status](../status.md) for measured support.

**D4. Alpha quality bar. Decided.** Alpha releases require the census
and coverage suites to show **no regressions**, not 100% exactness. The v0.2
release gates (zero tolerance, hardware lab, signed reproducible builds)
become a later stability milestone and stop blocking releases. Each alpha
publishes honest conformance numbers per CSS area.

**D5. Name. Decided: Div.** Since 11 November 2026 the product is Div:
the GitHub organization is build-with-div, the site is div.build and the
crates are `div-*` and `divui`. The registry name `div` is already taken.
Applications import `div` from `divui`. The command from `div-cli` is `div`.
On 9 November this was deferred, with these starting ideas, none checked:
*Glaze*, *Lacquer*, *Tessera*, *Cast* and *Kiln* (avoiding Facet, Patina,
Parity, Mica, Ember and Loom, already taken in Rust or UI).

**D6. Version line. Decided.** Publish under the new name as `0.1.0-alpha.N`,
with `0.x` minor bumps allowed to break the API. "v0.2 qualification" stays an
internal engine milestone.

## Alpha definition (alpha.1)

### alpha.1 definition, 16 November 2026

User decision, 16 November 2026: "yes let's update the definition". This
replaces the [9 November definition](#superseded-the-9-november-definition),
kept below as history. alpha.1 is a developer experience, the web platform
foundations the six samples need, ten shadcn components, a real-zoom
fidelity baseline, and the samples as proof. The platform items, their
tiers and the design decisions behind them are in the
[web platform plan](platform-plan.md).

States were checked against the code, tests and records in this repository on
25 December 2026: **done** (merged, with the test or record named), **partly**
(what is missing is named) or **not started**. **Waiting** marks a number that
the final measurement of alpha.1 will give. No dates are promised. `#N` links
are build-with-div/div PRs; `open-ui#N` names a PR in Open UI, the archived
repository that Div was imported from, without a link. Test names without a path are files in
`crates/divui/tests`; records are in [`docs/progress`](../progress).

#### 1. Developer experience

| Item | Owner | State | Behind it |
| --- | --- | --- | --- |
| CLI: `new`, `dev` (rebuild and restart), `build` (release binary for Windows and Linux) and `doctor` | framework | Done. `build` also writes the third-party notices beside the app | open-ui#93, the tests in `crates/div-cli`, [record](../progress/2026-12-25-shipping-and-testing-apps.md) |
| Project templates with test utilities (headless render, snapshot and pixel tests) | framework | Done: `minimal`, `default` and `shadcn`, all with a browser look, a style sheet, and light and dark | open-ui#106, [record](../progress/2026-12-25-new-project-look.md); `test_app_queries.rs`, `test_app_scale.rs`, `test_app_dialogs.rs` |
| App services: several windows, async runtime, clipboard, file dialogs, app menu, HTTP client | framework | Done. Since then also context menus, icons, window size and state, opening URLs and app folders, notifications, a tray icon, WebSockets and formatted text on the clipboard. The system's own file dialog has no automatic test | open-ui#96, open-ui#98, open-ui#99, open-ui#100, open-ui#101, open-ui#103, open-ui#105; `app_services.rs`, `http.rs`, `tasks.rs`, `window_events_oracle.rs`, the tests in `crates/div-platform/tests` |
| Docs: getting started, a tutorial, "coming from the web" and the API reference | docs | The full preview includes the guides, element pages and the [Rust API](../../site/src/content/docs/reference/rust.mdx). Public hosting awaits launch | `guides.rs`, `site_pages.rs` and `element_pages.rs` compile the code the pages show; records of the [guides](../progress/2026-12-25-app-developer-guides.md), [pages](../progress/2026-12-25-docs-pages-true.md) and [API](../progress/2026-12-25-rust-api-documentation.md) |
| A CSS support matrix generated from the census and coverage evidence | docs, from the fidelity data | Generated for the preview from the [paired Linux comparison](../progress/2027-01-01-chrome-comparison.md). Refresh on the frozen source | `tools/site/paired_support.py`, [`support.json`](../../site/src/data/support.json) |
| Installing the CLI and framework | release (F) | Cargo builds the CLI from source. The [registry rehearsal](../registry-distribution.md) checks all 16 packages and five optional native Skia downloads. Publication is pending. | The current `install-flow` workflow tests a Git revision on Windows and Linux. [RFC 0027](rfcs/0027-registry-distribution.md) specifies the release checks. |

#### 2. Web platform foundations

All of [Tier 0](platform-plan.md#tier-0-foundations), keyboard scrolling,
and three items from Tiers 1 and 2: V1 inline SVG core, C2 Canvas 2D core
(with the C1 `<canvas>` element it draws into) and web fonts.

| # | Item | Owner | State | Behind it |
| --- | --- | --- | --- | --- |
| 0.1 | S1 cascade and selectors (A1) | engine | Done: `stylesheet!`, `style!`, `css!`, sheets read at run time, layers, states and their invalidation | [#16](https://github.com/build-with-div/div/pull/16) to [#19](https://github.com/build-with-div/div/pull/19), [#70](https://github.com/build-with-div/div/pull/70), [#77](https://github.com/build-with-div/div/pull/77), [#84](https://github.com/build-with-div/div/pull/84), [#107](https://github.com/build-with-div/div/pull/107); `cascade_oracle.rs`, `style_sheets.rs`, [record](../progress/2026-12-25-style-sheets.md) |
| 0.2 | S7 literals | engine | Done: `calc()`, shorthands, colors and the logical properties | [#115](https://github.com/build-with-div/div/pull/115), [#174](https://github.com/build-with-div/div/pull/174); `calc_oracle.rs`, `shorthands_oracle.rs`, `everyday_css_oracle.rs`, [record](../progress/2026-12-25-shorthand-core.md) |
| 0.3 | S6 element identity and the `html`/`body` root | engine | Done | [#117](https://github.com/build-with-div/div/pull/117), [#122](https://github.com/build-with-div/div/pull/122), [#200](https://github.com/build-with-div/div/pull/200); `element_names_oracle.rs`, `document_root_oracle.rs` |
| 0.4 | S5 UA stylesheet | engine | Done, as `StylePreset::BROWSER`: the library's default is no preset, and the templates turn it on | [#129](https://github.com/build-with-div/div/pull/129), [#194](https://github.com/build-with-div/div/pull/194); `ua_defaults_oracle.rs`, `ua_form_controls_oracle.rs`, `ua_text_sections_oracle.rs`, [record](../progress/2026-12-25-defaults.md) |
| 0.5 | S3/S4 custom properties and media (A2 tokens and media) | engine | Done, with `matchMedia` and its change events | [#149](https://github.com/build-with-div/div/pull/149), [#154](https://github.com/build-with-div/div/pull/154), [#159](https://github.com/build-with-div/div/pull/159), [custom properties](../progress/custom-properties-2026-11-27.md); `custom_properties_oracle.rs`, `media_oracle.rs`, `match_media_oracle.rs` |
| 0.6 | R7 per-box cost and shaping cache | engine | Done: a shaping cache, smaller layout frames, and layout of only what changed | [#33](https://github.com/build-with-div/div/pull/33), [#165](https://github.com/build-with-div/div/pull/165); records of [inline cost](../progress/2026-12-25-inline-cost.md) and [incremental layout](../progress/2026-12-25-incremental-layout.md) |
| 0.7 | R4 damage and partial raster, R5 targeted sampling | engine | Done. Reuse of recordings between frames exists but is off by default | [#146](https://github.com/build-with-div/div/pull/146), [#158](https://github.com/build-with-div/div/pull/158), [#161](https://github.com/build-with-div/div/pull/161), [#176](https://github.com/build-with-div/div/pull/176); `present_damage.rs`, and `partial_raster.rs`, `paint_damage.rs` and `targeted_sampling.rs` in `crates/div-engine/tests` |
| 0.8 | Scheduled framework items | framework | Done | [#25](https://github.com/build-with-div/div/pull/25), [#27](https://github.com/build-with-div/div/pull/27), [#30](https://github.com/build-with-div/div/pull/30), [#31](https://github.com/build-with-div/div/pull/31), [#72](https://github.com/build-with-div/div/pull/72), [#171](https://github.com/build-with-div/div/pull/171), [#196](https://github.com/build-with-div/div/pull/196), [#201](https://github.com/build-with-div/div/pull/201) |
| 0.9 | I3 wheel direction, lines per notch, `deltaMode` | framework | Done | [#63](https://github.com/build-with-div/div/pull/63); `wheel_events.rs` |
| 0.10 | R1 `requestAnimationFrame` and T1 frame advance | framework | Done | [#47](https://github.com/build-with-div/div/pull/47); `animation_frames.rs` |
| 0.11 | O1 `ResizeObserver` | framework | Done | [#52](https://github.com/build-with-div/div/pull/52); `resize_observer.rs` |
| 0.12 | I1 Pointer Events and T1 test input | framework | Done | [#68](https://github.com/build-with-div/div/pull/68), [#72](https://github.com/build-with-div/div/pull/72); `pointer_events_oracle.rs` |
| 0.13 | T3 WPT script translation | components, for the engine tools | Done for animation frames, resize-observer, pointerevents, web-animations, CSS animations, transitions and easing, and the 2D canvas. The ledger of each suite lists its tests and their state | [#32](https://github.com/build-with-div/div/pull/32), [#113](https://github.com/build-with-div/div/pull/113), [#116](https://github.com/build-with-div/div/pull/116), [#124](https://github.com/build-with-div/div/pull/124); `tests/wpt-script/ledgers`, [canvas record](../progress/2026-12-25-wpt-canvas.md) |
| I2 | Keyboard scrolling (sample-markdown MD-23) | framework | Done | [#86](https://github.com/build-with-div/div/pull/86), [#89](https://github.com/build-with-div/div/pull/89); `keyboard_scroll_oracle.rs` |
| 1.4 | V1 inline SVG core, painted Chromium's way | SVG | Done, with text, `<image>` and `foreignObject`. Missing: chart labels do not have Chromium's antialiasing yet | [#49](https://github.com/build-with-div/div/pull/49), [#71](https://github.com/build-with-div/div/pull/71), [#97](https://github.com/build-with-div/div/pull/97), [#104](https://github.com/build-with-div/div/pull/104); `inline_svg_corpus.rs`, `inline_svg_oracle.rs`, `inline_svg_text.rs`, `svg_label_text.rs`, records of [SVG](../progress/svg-apps-2026-12-25.md) and [its text](../progress/2026-12-25-svg-text-in-document.md) |
| 1.6, 2.1 | C1 `<canvas>` element and C2 Canvas 2D core (`div-canvas`) | Canvas 2D | Done, with images, patterns, filters, text, export and `OffscreenCanvas`. WebP export gives PNG | [#48](https://github.com/build-with-div/div/pull/48), [#118](https://github.com/build-with-div/div/pull/118), [#126](https://github.com/build-with-div/div/pull/126), [#191](https://github.com/build-with-div/div/pull/191); `canvas_api.rs`, `canvas_export_bitmaps.rs`, `canvas_fallback.rs`, `chromium_traces.rs` in `crates/div-canvas/tests` |
| — | Web fonts | fidelity (rasterization), engine (`@font-face`) | Done: WOFF and WOFF2, `@font-face` in sheets, `unicode-range` | open-ui#97, [#51](https://github.com/build-with-div/div/pull/51), [#100](https://github.com/build-with-div/div/pull/100), [#103](https://github.com/build-with-div/div/pull/103); `font_face_rule.rs`, `native_webfont_fontations.rs`, [record](../progress/2026-12-24-text-fonts.md) |

Items of Tiers 1–3 that were planned for later and are part of alpha.1: UI
Events, ARIA mapping, `@keyframes` and transitions from rules,
`IntersectionObserver`, `::before`/`::after`, cursors, SVG text, paint servers
and clips, `Selection`, `user-select`, `contenteditable`, clipboard events,
list markers, tables, form controls with pickers, `popover`, anchor
positioning, `inert`, `toDataURL`, `<img>`, links, drag and drop, scroll-driven
animations, and `OffscreenCanvas`. alpha.1 also has things that were in no
tier: printing to PDF, `<video>` for frames that the app decodes, contrast
themes, notifications, a tray icon and WebSockets. Their tests and named gaps
are in the records of 24 to 28 December in [`docs/progress`](../progress).

On 16 November everything in Tiers 1–3 of the
[platform plan](platform-plan.md#2-recommended-order) was moved to alpha.2 or
later. The list is kept as it was then; the paragraph above says what is in
alpha.1 all the same.

- Tier 1:
  - I2 UI Events completeness;
  - R3 `devicePixelRatio` and S4 `matchMedia` change events;
  - H8 ARIA mapping;
  - the quick fixes S11 text decoration, A4 `visibility` and S8
    `::before`/`::after`;
  - A2 `@keyframes` and A1 transitions from rules;
  - A3 Web Animations;
  - O3 `MutationObserver` and O2 `IntersectionObserver`;
  - S13 cursors and O4 `FontFace`;
  - R2 frame pacing;
  - T2 trace-harness steps.
- Tier 2:
  - C3 the rest of Canvas 2D, and R4 canvas slots;
  - V2 SVG text, V3 paint servers and clip, V5 SVG hit testing;
  - E2 Selection and Range, S14 `user-select`, E1 `contenteditable`;
  - S9 list markers, S10 tables, H3 form-control metrics, S12 text
    snapping;
  - H5 `popover`, H7 `inert`, H6 anchor positioning;
  - V4 SVG geometry APIs, C4 `toDataURL`, H1 `<img src>`, H2 links;
  - E3 IME and I5 clipboard events;
  - I4 geometry, scroll and focus details, S15 `touch-action`.
- Tier 3: I6 drag and drop, R6 compositor layers, C5 WebGPU canvas, A5
  scroll-driven animations, A6 View Transitions, A7 retained children, I7
  window chrome, E4 `EditContext`, C6 `OffscreenCanvas`, C7 WebGL2, and
  KaTeX and Mermaid.

#### 3. Components

Ten shadcn components in light and dark themes: button, input, label,
card, badge, separator, checkbox, switch, tabs and dialog, with the dialog
on a top layer. Each is compared with shadcn rendered in pinned Chromium
by the components harness at the four census profiles, and its exact result
per profile is published. The numbers below are from
[`reference-v1.json`](../../tests/fidelity/components/evidence/reference-v1.json),
measured at `5c227193` on 26 November 2026 at real zoom, before layout in
device pixels and most of the later component work. The numbers in the last
column were measured at `245909e0` on 26 December 2026, before the last features
of alpha.1 were merged.

| Component | Owner | State | Exact on 26 November | Exact on 26 December |
| --- | --- | --- | --- | --- |
| separator | components | Done, open-ui#91 | 8 of 16 | 16 of 16 |
| button | components | Done, open-ui#102, [record](../progress/2026-12-25-component-props.md) | 19 of 80 | 78 of 80; the new icon sizes have no reference page |
| badge | components | Done, open-ui#102 | 10 of 48 | 20 of 48 |
| card | components | Done, open-ui#102 | 0 of 16 | 16 of 16 |
| label | components | Done, open-ui#102 | 2 of 8 | 8 of 8 |
| tabs | components | Done, [#23](https://github.com/build-with-div/div/pull/23) | 3 of 24; 4 of 5 behavior traces the same as Radix | 24 of 24 |
| switch | components | Done, [#56](https://github.com/build-with-div/div/pull/56) | 1 of 48; 3 of 3 traces | 1 of 48 |
| input | components | Done, [#60](https://github.com/build-with-div/div/pull/60) | 0 of 32; 3 of 3 traces | 24 of 32 |
| checkbox | components | Done, [#81](https://github.com/build-with-div/div/pull/81) | 12 of 40; 3 of 3 traces | 40 of 40 |
| dialog | components, on the engine's A3 top layer | Done: [#190](https://github.com/build-with-div/div/pull/190), [record](../progress/dialog-2026-12-25.md); top layer, modal dialog and focus in `dialog_oracle.rs`, `dialog_wpt.rs` and `top_layer_paint.rs` | Not in the comparison | Not in the comparison yet: it needs a new reference page |

`crates/div-components/tests/component_states.rs` compares the hover, focus,
pressed, disabled and invalid styles of the controls with values recorded in
Chromium 147. Components beyond these ten are listed in the
[crate's README](../../crates/div-components/README.md); they have tests, but
no pixel comparison with shadcn/ui.

#### 4. Fidelity

| Item | Owner | State | Behind it |
| --- | --- | --- | --- |
| Real-zoom oracle above scale 1 (RFC 0010) | fidelity | Done | [#55](https://github.com/build-with-div/div/pull/55), [#59](https://github.com/build-with-div/div/pull/59) |
| A published real-zoom baseline per CSS area: the census and CSS Grid coverage at the four profiles | fidelity, engine | 1 January preview at `37167f8a`. Main suite 22,838 of 23,728, Grid 3,699 of 4,212, HTML dialog 234 of 284 exact | [record](../progress/2027-01-01-chrome-comparison.md), [`support.json`](../../site/src/data/support.json), [status](../status.md#measured-against-chrome) |
| Layout in device pixels (RFC 0011), brought forward from alpha.2 | engine | Done | [record](../progress/2026-12-24-device-pixel-layout.md) |
| Each owner's non-1x oracles recaptured at real zoom ([the RFC 0010 inventory](rfcs/0010-real-zoom-oracle.md#affected-tracks)) | each oracle's owner | Partly: text, web fonts, the showcase and the components. The rest of the inventory is open | [#62](https://github.com/build-with-div/div/pull/62), [#64](https://github.com/build-with-div/div/pull/64), [#65](https://github.com/build-with-div/div/pull/65), [#73](https://github.com/build-with-div/div/pull/73) |
| No census or coverage regression on any engine change (D4), measured from the real-zoom baseline | every engine change | Gate in force. No changed Div pixels in the paired 29 December and January builds. Historical count differences remain open. Repeat on the frozen candidate | [paired comparison](../progress/2027-01-01-chrome-comparison.md), [December record](../progress/2026-12-29-comparison.md), [regressions record](../progress/regressions-2026-12-25.md) |

Exactness is the target, not the release condition. alpha.1 publishes
the measured exact counts; it does not require them to reach a number.

#### 5. Proof: the samples

Each of the six samples (canvas, charts, editor, interactions, motion and
markdown) runs its main scenario on Div, and that scenario is measured
against its npm original in pinned Chromium. The seventh sample repository,
build-with-div/sample-git, is the first dogfood app: it is written for Div
with the public API, so it records framework gaps rather than a comparison
with an npm original. The samples are evidence that
the platform items above are enough; they are not alpha.1 deliverables
themselves.

The definition did not say what a main scenario is. These are the seven:

| Sample | Main scenario | State | What it added to Div |
| --- | --- | --- | --- |
| motion | Motion's `animate()`, stagger and sequences, frame by frame against Motion | Runs on a development copy | [Record](../progress/2026-12-25-samples-motion-interactions.md); `pointer_movement.rs`, `focus_options.rs` |
| interactions | A react-resizable-panels group: drag, collapse, keys, nesting | Runs on a development copy | The same record; `item_outline.rs` |
| editor | CodeMirror's page: line numbers, scrolling, cursor, selection and key commands. Typing is not part of it. Div has `contenteditable` input since then; the sample does not use it | Runs on a development copy | [Record](../progress/2026-12-25-editor-markdown.md); `editing_host_focus.rs`, `line_break_rects.rs`, `padded_line_scroll.rs` |
| markdown | A README page with the unchanged github-markdown-css | Runs on a development copy | The same record; `anonymous_table_rects.rs`, `number_line_height.rs` |
| canvas | An Excalidraw-style board with rough.js's sketched shapes, on `<canvas>` | Runs on a development copy | [Record](../progress/2026-12-25-samples-canvas-charts.md); `text_selection_oracle.rs` |
| charts | shadcn's bar, line and area charts, animation off | Runs on a development copy. The antialiasing of the axis labels differs from Chromium | The same record; `svg_label_text.rs` |
| git | The app itself: status, stage, commit, history, branches, remotes. It has no original | Not brought to the current Div yet | [Framework gaps it found](../progress/tracks/framework.md#dogfood-gaps-sample-git) |

"Development copy" means that the sample builds against an unpublished commit
of Div. Its repository gets the final version, with the measured numbers, when
that commit is on `main`: the numbers are **waiting**.

This repository also has apps of its own in `examples/rust`: `editor`,
`markdown`, `chart-dashboard`, `canvas-board`, `canvas-game`, `motion` and
others. Each has headless tests; none is compared with an npm original.

Live reload of markup and app installers can follow alpha.1.
For installers there is a guide with packaging tools that others make.
Dropdown-menu, tooltip, select, toast, scroll-area and notifications were on
this list too; they are in alpha.1
([components track](../progress/tracks/components.md)).

Not promised in alpha.1: API stability, Windows accessibility behavior,
signed installers, auto-update.

### Superseded: the 9 November definition

Superseded on 16 November 2026 by the definition above. Kept as history.

A developer can:

1. `cargo install <name>-cli`, then `<name> new my-app --template shadcn`.
2. `<name> dev`: fast incremental rebuild and restart on save.
3. Build an app with 10 shadcn components: button, input, label, card, badge,
   separator, checkbox, switch, tabs and dialog, in light and dark themes.
   Each is compared against shadcn rendered in Chromium with our harness, and
   its exact-pixel result per profile is published. Exactness is the target,
   not the release condition.
4. Use app essentials, integrated from existing crates rather than built:
   multiple windows, an app menu, file open and save dialogs, clipboard, an
   async task runtime and an HTTP client.
5. `<name> build` produces a release binary for Windows and Linux.
6. Read a docs site: getting started, a tutorial, the "coming from the web"
   guide, the API reference, and a published CSS support matrix generated
   from the census.

Moved to alpha.2: dropdown-menu, tooltip, select, toast, scroll-area, live
reload of styles and markup, notifications, installers and macOS.

Not promised in alpha: API stability, Windows accessibility behavior, signed
installers, auto-update.

## Workstreams

As planned in November 2026, kept as history: some of what is listed for alpha.2
here is in alpha.1. The
[definition above](#alpha1-definition-16-november-2026) says what alpha.1 has.

Each track is split into the independent units listed. "Owns" means no other track edits those paths
without an RFC.

### A. Engine: rendering and web-platform mapping

Owns `div-style`, `div-layout`, `div-paint`, `div-text`,
`div-engine` and the qualification tooling.

| Unit | Deliverable | Parallel? |
| --- | --- | --- |
| A1 Typed style rules (D1) | `css!`/`style!` macros with compile-time validation and conflict detection; `stylesheet!` compiling selectors and variants to typed conditions; typed values emitted without runtime re-parsing; style invalidation on state change; `pointerleave` when the pointer leaves the window and `:active` on ancestors; cascade order and specificity checked against Chromium | One owner; critical path and the largest unit |
| A2 Tokens, colors and media | Typed theme tokens for `var()`; `oklch()` and `color-mix()` converted exactly as Chromium does; typed media conditions (width, `prefers-color-scheme`, `prefers-reduced-motion`) | Colors start now; tokens and media after A1's data model |
| A3 Top layer and dialog | Top layer, modal dialog, focus trap, dismissal and z-order for alpha.1. Popover and anchor positioning for menus and tooltips in alpha.2 | Parallel with A1 |
| A4 Conformance by area | For alpha.1, only the areas the 10 components use. Other coverage suites (grid, merged in open-ui#88; tables, transforms) after alpha.1. Merges are serialized where areas share `block.rs` | Low priority until alpha.1 |
| A5 Performance and resources | Benchmark harness against GPUI and iced (startup, idle RSS, frame time). Prove or add offscreen culling. List virtualization primitive. Results gate any published benchmark | Parallel; measure in week 0 |
| A6 Real-font text | Baseline Geist and Inter at shadcn's sizes and weights on Linux and Windows against Chromium; repair the installed-font advance and the largest real-font differences | Parallel; on the critical path for component exactness |

### B. Application framework

Owns `openui` (the public crate), `div-platform` and the new CLI and
devtools crates.

| Unit | Deliverable | Parallel? |
| --- | --- | --- |
| B1 OS services | Integrate existing crates where possible. alpha.1: multi-window, app menu, file dialogs, clipboard, async runtime, HTTP client. Later: tray, notifications, drag and drop, global shortcuts, single instance, deep links | Parallel |
| B2 App architecture | Router and navigation, async resources and suspense, forms and validation, global state and stores, error boundaries, i18n, asset pipeline (fonts, images, icons) | Mostly parallel |
| B3 Tooling | CLI (`new`, `dev` as rebuild and restart, `build`), project templates and test utilities (headless render, snapshot and pixel tests) for alpha.1. Live reload of styles and markup, `bundle` and the devtools inspector in alpha.2 | Parallel after the CLI skeleton |
| B4 Platform adapters | macOS adapter (window, input, text through CoreText, accessibility); Windows IME, drag and drop and packaging checks | macOS is the largest unit; blocked on hardware and a macOS oracle (D3) |

### C. Component ecosystem

New `components/` workspace (or repo), consuming the public crate only.

| Unit | Deliverable | Parallel? |
| --- | --- | --- |
| C1 Tailwind bridge | Compile-time mapping of Tailwind v4 utility classes and variants to A1's typed rules (unknown class fails the build); shadcn theme as typed tokens | After A1 lands |
| C2 Primitives | Radix-equivalent behaviors in Rust. alpha.1: dialog, tabs, roving focus, dismissable layer. alpha.2: popover, menu, select, tooltip, collapsible, portal | Independent of each other; dialog needs A3 |
| C3 shadcn components | Each component is compared against shadcn rendered in Chromium with our harness and its result published | Static ones (button, card, badge, separator, label) can start now with inline styles and sRGB stand-ins for theme colors |
| C4 Assets | Lucide icons; Geist and Inter fonts bundled | Parallel |
| C5 Port assistant | Tool that translates React plus Tailwind JSX into `view!` code, to port more libraries at scale | Later in alpha |

### D. Docs and education

Owns `docs/guide/` (new) and the API reference.

- Getting started, tutorial (build a notes app) and core concepts.
- **Coming from the web**, a translation guide (see below).
- A CSS support matrix generated from census and coverage evidence.
- A cookbook.
- Every unit is parallel by section. The guide needs engine facts from A5.

### E. Brand and web presence

Own repo for the website.

- Name (D5, decided: Div), logo and visual identity, domain, GitHub org, crates.io names.
- Landing page: a live side-by-side pixel diff with Chromium, a component
  gallery, and benchmarks against GPUI and iced once they are measured.
- Docs site infrastructure (a static site generator plus rustdoc), community
  channel (Discord or GitHub Discussions), and a launch post.

### F. Release and feedback loop

- Alpha release engineering: three-platform CI, versioning, changelog,
  templates and a release checklist. Cadence: an alpha every two weeks.
- Feedback: issue templates, a "missing CSS feature" report that names the
  WPT area, and an opt-in crash report.
- **Dogfood apps**, built with only the public API: a notes app, a
  settings and dashboard app, and a chat client. Each gap they hit becomes a
  tracked issue for A, B or C.

## Dependencies and critical path

```
D5 name (Div) ──► rename crates ──► E site/docs infra ──► launch
D1 ──► A1 typed rules + invalidation ──► A2 tokens/media ──► C1 Tailwind ──► C3 interactive components
A2 oklch/color-mix ─────────────────────────────────────────┘
A6 real-font text ──► C3 exact results
A3 top layer ──► C2 dialog ──► C3 dialog
B3 CLI skeleton ──► templates ──► D getting started
A5 measurements ──► E benchmarks on the website
Mac hardware decision ──► B4 macOS (long pole for alpha.2)
```

Start immediately, with no dependencies: A2 colors, A3, A5, A6, B1 (each
service), B2, B3, C3 static components, C4, D outline, E naming and site, and
F CI and cadence.

Phases:

1. **Week 0: decisions, setup and baselines.** D6 answered (D5, the name, was
   deferred then and decided as Div on 11 November); AGENTS.md updated; track branches and worktrees created; a shared prebuilt Skia for
   all worktrees; one-page RFCs for the cascade and invalidation data model
   and the CLI layout. Two measurements before building: A5's startup,
   memory and frame-time baseline, and A6's Geist and Inter baseline at
   shadcn sizes.
2. **Build.** Three or four tracks at a time:
   - A: A1, then A2 and A3 (one engine lead, so engine merges stay serial);
   - B: B1 and B3;
   - C: C3 static components, then C1 and C2;
   - D+E, a lighter docs and brand lead, started when usage allows.

   Engine PRs run focused tests; full census runs from one queue, at least
   before each engine merge batch and each alpha. Weekly integration on
   `main` with census nonregression.
3. **alpha.1.** When the [alpha.1 definition](#alpha1-definition-16-november-2026)
   is met on Windows and Linux.
4. **alpha.2 onward.** macOS, installers, more components, and C5, driven by
   user feedback.

## Coming from the web: first answers

These answers go into the guide (D). Items marked *verify* need an engine
check (A5) before publication.

| Web concept | In this framework |
| --- | --- |
| The DOM | Still exists as a retained element tree (`Document`, `Element`), but you rarely touch it. You write `view!` markup with signals; updates are fine-grained, with no virtual DOM diffing (as in Solid or Leptos). |
| JS performance tuning | There is no JS engine, GC or IPC bridge. Event handlers are compiled Rust. |
| Reflow and repaint | Still real: style, layout and paint cost the same kinds of work as in Chromium. Avoiding layout thrash still matters, but there is no forced synchronous layout across a JS boundary. |
| Lazy loading | Network lazy loading mostly disappears, because assets are bundled. Lazy *construction* still matters: virtualize long lists to save memory and layout time. |
| Above the fold | No network waterfall, so it becomes "time to first frame". Keep startup work small and defer non-visible work. |
| Offscreen content | Layout runs for the whole tree. Whether offscreen content is painted or rastered is *verify*: damage tracking exists, but paint cull bounds are not yet proven conservative (A5). |
| CSS | The same CSS semantics, checked against Chromium. A support matrix shows exactly what is measured, area by area. |
| npm packages | Crates. UI libraries are ported (C3, C5), not loaded. |
| `fetch`, `localStorage` | A Rust HTTP client and storage APIs supplied by the framework (B2, B4). |

## Risks

- **Scope.** "Batteries included" is large. Keep alpha.1 to the definition
  above and let dogfood apps choose the next batteries.
- **Engine capacity (16 November 2026; the items are done, see sections 2
  to 4).** One engine track carried, in
  series: the Tier 0 engine items (0.1–0.7, with 0.13's tools), A3 top
  layer and dialog, RFC 0011 (layout in device pixels, not yet written),
  the engine's real-zoom oracle recaptures under RFC 0010, and the layout
  root causes routed to it from the census classification
  ([#45](https://github.com/build-with-div/div/pull/45)). Each merges one
  PR at a time. alpha.1 waits on all of them; this risk is recorded, not
  decided.
- **Merge contention in the engine.** `block.rs` is about 40,000 lines;
  serialize merges there and keep A-track PRs small.
- **Typed rules versus cascade semantics.** Compile-time typed rules must
  still reproduce CSS cascade order, specificity and inheritance exactly;
  the Chromium oracle checks this.
- **Real-font text.** Component exactness depends on Geist and Inter matching
  Chromium; current real-font evidence is much weaker than the Ahem census.
  A6 measures first, and alpha claims stay per component.
- **macOS.** CoreText text must match Chromium's macOS rendering, and that
  needs Mac hardware and a macOS oracle as Windows needed one.
- **Capacity.** One full census at a time (about 75 minutes), 50 GB per
  worktree target directory cap useful parallelism at three or four tracks.
- **Performance claims.** Nothing is published until A5 measures it; CPU
  raster at high DPI may lose frame-time comparisons until the GPU path is
  promoted.
- **Fidelity claims.** Publish measured numbers only; the support matrix keeps
  the claims honest.
- **Process.** AGENTS.md's single-PR rule must change before tracks run in
  parallel (D2).
- **Steps outside the repository.** Buying domains, creating the GitHub
  organization and trademark filings.
