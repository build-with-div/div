# Third-party material in `components/`

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

| Material | Version | License | Where | How it is used |
| --- | --- | --- | --- | --- |
| shadcn/ui component and theme sources | `shadcn@4.23.0` (`96da9cc`) | MIT | `reference/shadcn/` with [LICENSE.md](../../tests/fidelity/components/reference/shadcn/LICENSE.md) | Vendored; some are rendered into the reference pages. The Rust components are reimplementations of the same designs. |
| Tailwind CSS (preflight and theme) | 4.3.5 | MIT | compiled into `reference/pages/reference.css` | Build tool; its generated CSS is committed in the reference pages. |
| tw-animate-css | 1.4.0 | MIT | compiled into `reference/pages/reference.css` | Imported by shadcn's theme. |
| React, React DOM | 19.3.1 | MIT, Copyright (c) Meta Platforms, Inc. and affiliates | npm, `reference/package-lock.json` | Build tool; renders the fixtures to static markup. Bundled, minified with its `@license` comments, into `reference/pages/interactive.js`, which renders the trace fixtures in Chromium. |
| Radix UI (`radix-ui`) | 1.8.1 (`@radix-ui/react-tabs` and `react-roving-focus` 1.2.1, `react-switch` and `react-checkbox` 1.4.1) | MIT, Copyright (c) 2022 WorkOS | npm | The primitives shadcn's components render. Bundled, minified, into `reference/pages/interactive.js` with a license banner. `crates/div-components/src/primitives/` ports the behavior of its tabs, roving focus, switch and checkbox to Rust. |
| class-variance-authority | 0.7.1 | Apache-2.0 | npm | Build tool. Not committed. |
| cn | 0.5.2 | MIT | npm | Build tool. Not committed. |
| esbuild | 0.28.2 | MIT | npm | Build tool. Not committed. |
| Geist and Geist Mono (`geist`) | 1.9.2 | SIL OFL 1.1 | `assets/fonts/geist/` with [OFL.txt](../../tests/fidelity/components/assets/fonts/geist/OFL.txt) | Bundled: `Geist-Variable.woff2` and `GeistMono-Variable.woff2`, unmodified. Loaded by the reference pages and compiled into `div-components`. |
| Inter (`inter-ui`) | 4.1.1 | SIL OFL 1.1 | `assets/fonts/inter/` with [OFL.txt](../../tests/fidelity/components/assets/fonts/inter/OFL.txt) | Bundled: `InterVariable.woff2`, unmodified. As for Geist. |
| Lucide icons for React (`lucide-react`) | 1.70.0 | ISC | npm, `reference/package-lock.json` | Build tool; renders the icons shadcn's components import (the checkbox's `CheckIcon`) into the reference pages. Bundled, minified with its `@license` comment, into `reference/pages/interactive.js`. |
| Lucide icons (`lucide-static`) | 1.70.0 | ISC | `assets/icons/lucide/` with [LICENSE](../../tests/fidelity/components/assets/icons/lucide/LICENSE); `tests/fidelity/fixtures/svg-lucide-v1/` and `tests/fidelity/fixtures/svg-paint-v1/` | Bundled: the 20 icons the new-york-v4 components import, unmodified. The shapes of 11 of them (check, chevron-down, chevron-right, chevron-up, circle, circle-check, info, loader-2, octagon-x, triangle-alert, x) are copied unmodified into `crates/div-components/src/icons.rs`, which draws them as inline SVG. The SVG fixtures in `tests/fidelity/fixtures/svg-lucide-v1/` and `tests/fidelity/fixtures/svg-paint-v1/` embed the 20 icons' markup without the `@license` comment in their JSON, and their PNGs are renders of it; the notice is at tests/fidelity/components/assets/icons/lucide/LICENSE. |
| tw-animate-css | 1.4.0 (`c20dc32`) | MIT | `reference/tw-animate-css/` with [LICENSE.md](../../tests/fidelity/components/reference/tw-animate-css/LICENSE.md) | Vendored, not compiled in. The popup animations of the Rust components are reimplementations of its utilities. |

The fonts are under the SIL Open Font License 1.1: they may be bundled and
redistributed with their license, but not sold by themselves, and a modified
font (subsetting counts) may not keep the Reserved Font Name. They are
therefore bundled unmodified, byte for byte as published; `build.mjs --check`
and `tests/fidelity/components/assets/manifest.json` hold their SHA-256 digests, and
`.gitattributes` keeps git from converting the CRLF line endings of the
license and SVG files.
