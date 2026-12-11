# RFC 0004: Opt-in style presets

Status: proposed, 11 November 2026. Owner: engine track (Workstream A).
Consumers: framework track (`openui`, app and window API), components track
(shadcn library), docs and website. Builds on
[RFC 0001](0001-typed-style-rules.md).

## Problem

Div has no user-agent stylesheet. An element starts from CSS initial
values plus a native `display` default chosen by its kind
(`Engine::create_native_element`). The tag name is not kept:
`tag_definition` in `openui/src/element.rs` maps `p`, `h1` to `h6`, `ul`,
`ol`, `section` and others to `ElementTag::Div`. So `<h1>` and `<p>` render
the same, and no selector can tell them apart: the A1 matcher, not yet
merged, compares a type selector with the one name `local_name` gives each
`ElementTag`. Form controls are the
exception: `div-paint` ports Chromium's `NativeThemeBase` painting for
buttons, text fields, selects, checkboxes, radios, range, meter, progress,
color, date and file inputs, with control metrics hard-coded in the painter.

Unstyled stays the default. Developers also need a known starting point:

- (a) **none**: today's behavior, the default;
- (b) **browser**: Chromium 147's defaults, which also covers Edge;
- (c) **components**: the shadcn-based library's base (browser defaults,
  Tailwind's preflight and the theme tokens);
- (d) **custom**: the developer's own base sheets, or none.

Today the only browser defaults are partial tables in the WPT porter
(`_UA_DEFAULTS` in `tools/wpt/port_wpt.py`), which bake Chromium's values
into each census fixture as explicit styles.

## Proposal

### API (`openui`, over `div-engine`)

```rust
pub enum UserAgentStyle { None, Browser }            // (a), (b)
pub struct StylePreset {
    pub user_agent: UserAgentStyle,
    pub base: &'static [&'static StyleSheet],        // author origin, adopted first
}
impl StylePreset {
    pub const NONE: Self;                            // default
    pub const BROWSER: Self;                         // Browser, no base sheets
}

App::new("dev.example.notes")
    .style_preset(StylePreset::BROWSER)               // default for every window
    .window(WindowSpec::new("main").style_preset(div_components::PRESET), view)
    .run()?;
document.set_style_preset(StylePreset::NONE)?;       // at run time
```

A preset belongs to a `Document`, so each window can differ. The app value
is the default for new windows. Changing it after the first frame restyles
the whole document (for example a devtools toggle). (d) is any
`StylePreset { user_agent, base }` built from the developer's own
`stylesheet!` sheets.

### Cascade

RFC 0001's cascade already has a user-agent origin, below every author rule.
`UserAgentStyle::Browser` fills that origin with one compiled `StyleSheet`.
`None` leaves it empty, so resolution is exactly today's path: initial values
plus native `display` defaults. `base` sheets are ordinary author sheets,
adopted before any other. They keep their own `@layer` statements, so the
document's layer order starts with theirs. That is how a web page loads
Tailwind's preflight, so the components preset layers exactly like the
shadcn reference pages. Element-attached `style:` declarations still beat
every rule. `revert` in an author rule rolls back to the preset's
user-agent value.

### Browser preset source and licensing

Chromium's `core/html/resources/html.css` is LGPL-2.0-or-later (KHTML and
Apple copyright). Firefox's `html.css` and `forms.css` are MPL-2.0. Div is
Apache-2.0 and links its sheets statically, so neither file is copied.
The preset is written from the WHATWG HTML Rendering section. The WHATWG
licenses that text CC BY 4.0, and portions in source code BSD-3-Clause; the
preset records the attribution in `NOTICE`. Where Chromium differs (form
control metrics, `font: -webkit-small-control`, focus rings, platform
sheets such as `linux.css`), the values come from Chromium's computed
style, measured by the oracle below. They are facts measured from the
running browser; no Chromium text is copied. **This needs a legal check
before the preset ships.** A Firefox preset is out of scope. MPL-2.0 is
file-level copyleft, so it could live in its own MPL-licensed file later,
but there is no Firefox oracle to verify it against.

## Prerequisites

1. **Element identity.** `NodeData` keeps a `LocalName` beside its kind: an
   interned HTML name (`h1`, `p`, `blockquote`, `code`, ...). `ElementTag`
   stays the layout and paint kind. Type selectors match `LocalName`, which
   amends RFC 0001's `Compound { tag: Option<ElementTag> }` to
   `Option<LocalName>`. Owners: `div-dom` (no owning track; one focused
   PR), `div-engine` (`create_native_element_named`), and the framework
   track (`tag_definition` passes the name; `view!` accepts the HTML
   elements the preset styles, not only today's list).
2. **Stylesheets and the cascade**, from A1 (`stylesheet!`, origins,
   layers, invalidation), plus what the user-agent sheet itself needs:
   system colors (`Canvas`, `CanvasText`, `ButtonFace`, `Field`,
   `LinkText`), `light-dark()` and `color-scheme`, and the internal values
   Chromium uses, compiled for the user-agent origin only.
3. **Form controls.** The `appearance` property (`auto`, `none`) controls
   whether native theme painting runs. So do Chromium's "styled control"
   rule (`LayoutTheme::IsControlStyled`), under which an author background or
   border drops the native look, and its `AdjustStyle` metrics, which move
   out of the painter into the preset. `None` keeps today's painting
   unchanged.
4. **Platform variants.** The browser preset selects the Windows or Linux
   additions that Chromium 147 applies on that platform.

## Verification

A **user-agent qualification suite**. Each page has no author CSS: the
HTML elements the preset styles, tables, lists, and every control type
in each state. Chromium 147 on Windows and Linux dumps `getComputedStyle`
for every longhand and captures pixels at the census profiles. The native
fixture builds the same tree with `StylePreset::BROWSER` and compares
`Element::computed_style` value by value, and pixels exactly. A property
that is not compared counts as a failure, not a pass. The components preset
is verified by the C3 reference pages it already serves. `None` must leave
the census and coverage unchanged (D4). As a final check, the porter's
`_UA_DEFAULTS` can be replaced by the preset, and the census must not change.

## Affected tracks

| Track | Change |
| --- | --- |
| engine | `LocalName` matching, user-agent origin per `Document`, the browser preset sheet in `div-style`, `appearance` and the styled-control rule, system colors, the qualification suite |
| framework | `AppSpec::style_preset`, `WindowSpec::style_preset`, `Document::set_style_preset`, `tag_definition` passing names, a wider `view!` element list, API docs |
| components | `div_components::PRESET`: browser defaults, preflight and tokens as base sheets in their own layers; components state the preset they expect |
| docs / website | a "Choosing a starting style" guide, with an example for each preset |

## Migration

Each step keeps `None` the default, so `main` stays green and census and
coverage cannot change until a fixture opts in.

1. This RFC.
2. `LocalName` in `div-dom` and the engine; the framework passes names.
   No visible change.
3. Type selectors on `LocalName` (engine), amending RFC 0001.
4. Engine: a user-agent origin slot per `Document`, empty by default.
5. A1's `stylesheet!` and cascade land (already planned).
6. Browser preset in parts, each with its suite: text and sections, then
   lists and tables, then forms (after prerequisite 3).
7. Framework API and docs; then the components preset after C1.

The project moves to `build-with-div/div` soon; this RFC moves with the
others.

## Amendment: `BROWSER` as the default preset

Status: proposed, 10 December 2026, by the framework track. The decision is
deferred until the opt-in evidence below exists. Nothing changes until it
is accepted. Engine owns this RFC and reviews the amendment.

### Problem

Every `divui` `Document` starts with `StylePreset::NONE`. `Document::new`,
`Document::with_viewport_metrics`, `HeadlessApp` and each `App` window all
start this way, and so does `StylePreset::default()`. A Div page therefore
has none of the defaults Chrome applies to the same markup: no margin on
`body`, `p` or the headings, no heading sizes, no `b`, `code` or `pre`
fonts. Ports of web pages and of npm packages assume those defaults, so
each port has to restate them, or it renders differently from Chromium.
The `BROWSER` sheet is growing in parts. Part 0 (S5a, merged) hides what
the HTML Standard hides and makes `html` and `body` blocks. Part 1 (S5b,
text and sections) is next. The samples and the components will opt in to
`BROWSER` first.

### Proposal

Once the evidence below is in, a new `Document` and every window start with
`StylePreset::BROWSER`, and `StylePreset::default()` returns `BROWSER`, so
the type's default and a document's starting preset stay the same.
`StylePreset::NONE` stays, unchanged, as an explicit opt-out:
`document.set_style_preset(StylePreset::NONE)`, and the app and window
setting when RFC 0004's `AppSpec::style_preset` and
`WindowSpec::style_preset` land. They do not exist yet; the flip should
follow them, so that an app can opt out before its first frame instead of
restyling after it.

### Trade-offs

- **Page and package ports** (the samples, the shadcn components, anything
  ported from HTML) gain the most. Their source assumes the browser's
  defaults, and the porting principle asks for Chromium's rendering with no
  workarounds. Under `NONE` each port restates those defaults by hand, and a
  restatement can drift from Chromium's values.
- **App authors who style everything themselves**, which is how Div apps are
  written today, gain nothing. They get margins they did not ask for, and
  must either reset them or opt out. This is the same cost a web author
  pays, which a preflight or reset sheet answers. The cost is one line:
  opting out.
- **Least surprise.** Div's promise is "renders like Chromium". A document
  that silently differs from Chromium until a setting is changed breaks that
  promise for anyone who has not read this RFC. An explicit `NONE` makes the
  unstyled starting point a stated choice.
- **Restyle cost.** The sheet adds matching work to every style
  recalculation. The opt-in measurements below must show it is acceptable
  for the samples. `NONE` keeps today's cost.

### Migration and opt-out

1. Before the flip, every first-party caller that depends on today's
   unstyled start says `StylePreset::NONE` explicitly, in its own PR per
   track. Then the flip changes no first-party result, and the diff that
   flips the default changes only the default and its tests.
2. The flip itself is one framework PR. It changes the default and the
   `StylePreset` docs, and adds a `CHANGELOG` entry naming the opt-out.
3. Third-party code is migrated the same way: a document that should stay
   unstyled sets `NONE`.

`NONE` keeps working without a deadline. Removing it is not proposed.

### Effect on tests and snapshots

Counted on main at `4e99e1b`. A `divui` document is built in:

- 45 `crates/divui/tests` files and 10 `crates/divui/src` files;
- 38 `crates/divui/examples` files and 9 `examples/rust` apps;
- the C ABI (`div-ffi`), one test;
- `tests/fidelity/components/render` (`HeadlessApp`).

Geometry and pixel expectations in these move wherever the sheet styles an
element they use. Part 0 moves almost nothing. Part 1 moves any test that
uses `body`'s margin, `p` or the headings. Under step 1 of the migration,
each of these files either sets `NONE` or has its expectations re-derived
from Chromium, never edited to match Div.

The census and coverage are not affected. The pixel-compare fixtures build
on `div-engine` and `div-dom` directly, not on `divui`, so they cannot
change with this default (decision D4). The components' reference pages
(C3) already compare against Chromium pages that have browser defaults, so
for them the flip should remove differences, not add them.

### Evidence needed before the flip

- **Opt-in results.** The samples and the components run with `BROWSER`
  set explicitly, and each reports its exact-match counts before and after,
  for pixels and computed style, against the same Chromium pages. The flip
  needs no regression in any of them.
- **S5b merged**, with RFC 0004's user-agent suite green for its elements.
  The flip carries at least part 1, so that "browser defaults" means the
  text and section defaults authors expect, not only part 0.
- **S6c merged: the document root through the engine.** In Chrome, `html`
  is the root and `body` sits inside it with an 8px margin. A `divui`
  document has neither: `Document::body()` returns the engine's viewport
  node (`Engine::root()`), which is the size of the viewport at 0,0, so no
  `html` or `body` rule can put content at Chromium's offset. The engine
  already supports root-aware documents, viewport → `html` → `body`
  (div-dom's `document_element()` and `body_element()`; census pages are
  built this way). S6c makes every `divui` document root-aware: it creates
  real `html` and `body` elements under the viewport, and
  `Document::body()` returns that `body`. S5b's `body { margin: 8px }` then
  applies as in Chrome.

  S6c is the fidelity lane's next item after S5b, written fresh from the
  specifications. It changes `divui`'s `Document` API, so the framework
  track reviews its API, and engine reviews its use of the engine.

  Its migration cost is counted with it. `body()` is no longer
  viewport-sized: its height becomes its content's height, and anything that
  relied on `body()` being the viewport moves (full-height layouts, hit
  testing on empty space, scrolling and resize observation of `body()`).
  `body()`'s identity is public API, so S6c records that change in its own
  RFC note before it merges. The opt-in results are measured with S6c in
  place.
- **First-party opt-outs.** Every first-party caller that needs `NONE` sets
  it explicitly (migration step 1). CI is green with those changes and with
  a trial flip.
- **Cost.** Style recalculation time for the samples, with and without the
  sheet, on the same machine.

### Affected tracks

| Track | Change |
| --- | --- |
| framework | reviews S6c's `Document` API; the default, `StylePreset` docs, `AppSpec`/`WindowSpec::style_preset` first, explicit `NONE` in `divui` tests and examples where needed, the changelog |
| fidelity | S5b; S6c, root-aware `divui` documents through the engine's existing support; the user-agent suite |
| engine | reviews S6c's use of the engine; no engine change is needed for the root |
| components | opt-in results; `HeadlessApp` in the render harness states its preset |
| samples | opt-in results |
| docs / website | "Choosing a starting style" leads with the default and shows the opt-out |
