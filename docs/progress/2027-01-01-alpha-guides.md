# Rust reference and alpha guides, 1 January 2027

The site calls the existing Rust API workflow and takes its artifact from
the same run. The [Rust guide](../../site/src/content/docs/reference/rust.mdx)
links to all three crate roots when the reference is present. The build
checks those links and the required rustdoc directories before copying the
pages to `dist/api`. Local guide builds without rustdoc show the Cargo
command. A manual site run saves a preview artifact
and skips Pages deployment. The configured Pages output stays `dist-cover`.

The installation guide, README and release notes describe installing the
CLI with Cargo and the optional verified Skia download. Until the alpha is
published, the repository instructions work without a release tag. The
Mac language reflects hosted tests and leaves interactive desktop acceptance
open. See the [five-host installation run](https://github.com/build-with-div/div/actions/runs/53098672504).

## Verification

On Windows ARM64 with the [bf151888 rustdoc artifact](https://github.com/build-with-div/div/actions/runs/53147121517)
in `DIV_RUSTDOC` and the website edits on that source tree, `npm test`
passed 31 tests in `site`. `npm run check-reference` passed, and
`node scripts/check-guide-examples.mjs` verified 42 examples. Both
`npm run build` with rustdoc and the standalone build succeeded. The
three generated API roots and search files are present only in the full
build with rustdoc. `npm run build:cover` produced no API directory.

The final preview uses the [1 January measurements](2027-01-01-chrome-comparison.md).
Two more tests check that the feature page takes its web counts from the
same source as the CSS tables, and that incomplete profiles fail the build.
The component figures use the [December comparison](2026-12-29-popup-text.md#component-comparisons).

On the rebased preview with these counts, 33 tests passed and the reference
and guide checks passed again. The local production build had 80 pages.
A link check resolved all 7,246 internal links and fragments across the
guide, site and API entry points. The cover still contained no API directory.

## Sources

Original website integration, tests and documentation. The generated
reference uses the existing Cargo documentation workflow. No new dependencies.
