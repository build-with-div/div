# div-components

shadcn/ui components for Div, with the behavior of the Radix primitives they
build on. The crate uses only the public `divui` crate. It is not published
yet: `div new --template shadcn` makes a project that uses it from Git.

```rust
use div::prelude::*;
use div_components::{Button, ButtonProps, ButtonVariant};

#[component]
fn Save() -> impl IntoView {
    let saving = create_signal(false);
    view! {
        <Button
            variant=ButtonVariant::Outline
            disabled=saving
            on:click=move |_| saving.set(true)
        >
            "Save"
        </Button>
    }
}
```

`cargo run -p components-gallery --features windows` (or `linux`) shows every
component, light and dark. The components are:

- **Forms:** Button, Checkbox, Combobox, Field, Form, Input, Label, Radio
  Group, Select, Slider, Switch, Textarea, Toggle, Toggle Group.
- **Over the page:** Alert Dialog, Command, Context Menu, Dialog, Dropdown
  Menu, Hover Card, Menubar, Popover, Sheet, Toast, Tooltip.
- **Navigation:** Breadcrumb, Navigation Menu, Pagination, Sidebar, Tabs.
- **Display and layout:** Accordion, Alert, Aspect Ratio, Avatar, Badge, Card,
  Collapsible, Kbd, Progress, Resizable, Scroll Area, Separator, Skeleton,
  Spinner, Table, and the Lucide icons they use.

The website's [components page](../../site/src/content/docs/components.mdx) shows
how to use them, and [this guide](../../site/src/content/docs/docs/guides/shadcn.mdx)
how to move a page from React and shadcn/ui. Use `div_components::prelude::*`
alongside `div::prelude::*` for styled components, their `Props` and state
types. The unstyled dialog parts live in `div_components::primitives::dialog`.

`disabled` and `invalid` take a `bool`, a signal or a closure. A Button or a
Badge with `href` is a link; shadcn's `asChild` around any other element is not
built.

Ten of them are compared with shadcn/ui in Chromium by the harness below; the
others have tests, but no such comparison. Measured results are in
[docs/progress/tracks/components.md](../../docs/progress/tracks/components.md).
Requests to the engine and framework crates go through an RFC under
`docs/alpha/rfcs/`.

| Path | What it is |
| --- | --- |
| `crates/div-components/` | The components, with their styles (`src/css.rs`, `src/states.rs`), the theme tokens (`src/theme.rs`), the preset (`src/preset.rs`), the icons (`src/icons.rs`) and the bundled fonts (`src/fonts.rs`). |
| `crates/div-components/src/primitives/` | Behaviors without style (roving focus, dismissal, dialogs, menus, selects, tabs and the rest, with their collection, controllable state, id and key helpers), ported from the pinned Radix source; see [RFC 0003](../../docs/alpha/rfcs/0003-component-primitives.md). |
| `tests/fidelity/components/assets/` | Geist, Geist Mono, Inter and Lucide icons, copied unmodified from the locked npm packages by `reference/build.mjs`, with their licenses and `manifest.json`. |
| `tests/fidelity/components/render/` | `div-components-render`, which renders each fixture with Div. |
| `tests/fidelity/components/reference/` | Pinned shadcn/ui sources and the Node build of the static reference pages. |
| `tests/fidelity/components/reference/pages/` | The generated pages, committed so captures need no Node, and the interactive pages (`trace-<id>.html`, with `interactive.js`) that run Radix in Chromium for the traces. |
| `tests/fidelity/components/traces.json` | The behavior traces: key presses and clicks on a fixture, and the attributes each snapshot records. |
| `tests/fidelity/components/harness/` | Chromium capture, comparison and evidence (`reference_harness.py`). |
| `tests/fidelity/components/evidence/` | Committed measurements: theme tokens, comparison results and trace results. |
| `crates/div-components/THIRD_PARTY.md` | Licenses of everything vendored or compiled in. |

## How a comparison works

1. `reference/build.mjs` renders each fixture in `reference/fixtures.tsx`
   with React's static renderer from the vendored shadcn sources, in a light
   and a dark page. Tailwind 4 compiles shadcn's `globals.css` into
   `pages/reference.css`, scanning only the generated pages. Every input is
   pinned by `package-lock.json` and `reference/shadcn/SOURCE.md`.
2. `div-components-render` builds the same fixture IDs with `view!` and
   the components in `div-components`.
3. `harness/reference_harness.py compare` captures each page with the pinned
   Chrome-for-Testing 147 at the four census profiles, renders the Div
   fixture at the same profile, and compares the RGBA bytes. Chromium uses
   the census real-font environment; Div uses the `chromium-linux-lcd`
   raster configuration with the pinned FreeType.
4. The results go to `evidence/reference-v<N>.json`: one row per fixture,
   theme and profile, exact or the number of differing pixels, with the
   image hashes and the Chromium, reference and renderer identities.

A fixture ID is `<component>-<state>-<theme>`. The two sides must list the
same IDs; tests on both sides check this against `reference/pages/manifest.json`.

## Commands

Rebuild or check the reference pages (Node 22, any platform):

```bash
cd tests/fidelity/components/reference && npm ci && node build.mjs --check
```

Build the renderer in WSL with the CI Skia flags (the census build
environment), then compare:

```bash
export FORCE_SKIA_BUILD=1 SKIA_NINJA_COMMAND=ninja CC=clang CXX=clang++
export SKIA_GN_ARGS='skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false extra_cflags += [ "-DSK_SUPPORT_LEGACY_CONIC_CHOP", "-DSK_ENABLE_LEGACY_SHADERCONTEXT", "-USK_ENABLE_AVX512_OPTS", "-DSK_AVOID_SLOW_RASTER_PIPELINE_BLURS", "-DSK_SUPPORT_LEGACY_ANISOTROPIC_MIPMAP_SCALE", "-DSK_SUPPORT_LEGACY_RRECT_TRANSFORM", "-DSK_LEGACY_INITWITHPREV_LAYER_SIZING", "-DSK_USE_FREETYPE_EMBOLDEN", "-DSK_GAMMA_EXPONENT=1.2", "-DSK_GAMMA_CONTRAST=0.2", "-USK_GAMMA_APPLY_TO_A8", "-fno-strict-aliasing", "-msse3", "-O2" ]'
cargo build --release --locked -p div-components-render
python3 tests/fidelity/components/harness/reference_harness.py compare \
  --renderer "$CARGO_TARGET_DIR/release/div-components-render" \
  --evidence tests/fidelity/components/evidence/reference-v1.json
```

Record Chromium's sRGB values of the theme tokens (rerun when the theme
changes; a test checks `crates/div-components/src/theme.rs` against it):

```bash
python3 tests/fidelity/components/harness/reference_harness.py tokens \
  --output tests/fidelity/components/evidence/theme-tokens-v1.json
```

Record which faces Chromium draws the font fixtures with; it fails if any
line uses a fallback instead of the bundled web font:

```bash
python3 tests/fidelity/components/harness/reference_harness.py fonts \
  --output tests/fidelity/components/evidence/fonts-v1.json
```

Compare each fixture element's border box with Chromium's
`getBoundingClientRect`, to tell layout differences from paint
differences. It is a diagnostic: it writes no evidence unless `--output` is
given, and boxes count as the same within half a layout unit (1/128 px):

```bash
python3 tests/fidelity/components/harness/reference_harness.py geometry \
  --renderer "$CARGO_TARGET_DIR/release/div-components-render"
```

Compare behavior with Radix running in Chromium. Each trace in
`traces.json` mounts a fixture, records the focused element and the listed
attributes of every element with a `data-slot`, then performs each step
(a key press or a click at the element's center) and records them again.
Elements are named by slot and position (`tabs-trigger#1`), and id
references (`aria-controls`) by the name they point to. It exits nonzero
unless every trace matches:

```bash
python3 tests/fidelity/components/harness/reference_harness.py trace \
  --renderer "$CARGO_TARGET_DIR/release/div-components-render" \
  --output tests/fidelity/components/evidence/traces-v1.json
```

`--fixture` and `--profile` select a subset; such a run is marked
`"complete": false` in its evidence. Images and diffs are written under
`out/components-reference/`. Captures are small: one browser per comparison,
four at a time by default. Do not run them during a full census.

## Themes

Each theme token is the value shadcn's `globals.css` gives it, an
`oklch()` color (`Token` in `crates/div-components/src/theme.rs`), and Div
resolves it as Chromium 147 does; a test checks each one against the sRGB
color Chromium computes (`evidence/theme-tokens-v1.json`). Components read
the tokens as shadcn's do, through custom properties: `var(--primary)`,
`calc(var(--radius) * 0.8)`, `color-mix(in oklab, var(--input) 30%,
transparent)` for Tailwind's `bg-input/30`, and rules on `:is(.dark *)` for
its `dark:` variants. So a page switches the theme of what is mounted, open
dialogs and menus included, and nothing is built again:

```rust
let root = current_document().document_element();
root.add_class("dark")?;                                // the dark theme
root.set_custom_property("--primary", "#2563eb")?;      // one token
root.apply_style(&my_theme.custom_properties())?;       // a whole `Theme`
```

An app's own markup follows too when it writes `var(--muted-foreground)`.
As in shadcn, `dark` belongs on the root: menus and dialogs are mounted on
the body, outside a smaller element that has the class.

`with_theme(theme, build)` is for a sample that keeps its theme whatever the
page does: what it builds holds the theme's values.

`PRESET` styles the page around the components: the browser's defaults, the
tokens as custom properties (`var(--primary)`), which a `dark` class on any
element switches inside it, and Tailwind's reset in `@layer base`, so an
app's own rules win. `App::new(..).style_preset(div_components::PRESET)` turns
it on. Without it the components bring the tokens' defaults themselves, below
every sheet of the app.

## Styles

Components set the computed values of Tailwind's compiled classes
(`reference/pages/reference.css`) declaration by declaration, after
preflight's reset (`box-sizing: border-box; margin: 0; padding: 0;
border: 0 solid`); see `crates/div-components/src/css.rs`. Where Div's
style literals cannot express a value, the typed value is set instead:
`width: fit-content`, `container-type`, `container-name`
and grid placement. `border` is set as longhands, and `line-height` is
Tailwind's `calc()` ratio (`text-sm` is `calc(1.25 / 0.875)`).

## Fonts and icons

The reference pages use Geist as `--font-sans` and Geist Mono as
`--font-mono`, as the shadcn/ui site does, plus Inter as `--font-inter`.
The `@font-face` rules come from `FONT_FACES` in `reference/build.mjs`;
`div_components::fonts::register_fonts` registers the same files with the
same descriptors, and a test checks both against `assets/manifest.json`.
The crate builds from its own copies in `crates/div-components/assets`, and
its `assets` and `licences` folders hold the licences of what it bundles.
The Lucide icons that the components use are inline `<svg>` elements in
`src/icons.rs`.
