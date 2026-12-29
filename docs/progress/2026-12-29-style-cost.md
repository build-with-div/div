# Cost of styled rows, 29 December 2026

## What changed

The engine used to format two debug strings for each renderer longhand
it compared. The generated values now compare their fields. The engine
remembers what each pair of shared styles invalidates and reuses the
first resolution of a single leaf. A change confined to ink, including
the ink of an inherited placeholder, can keep the layout.

The selector buckets for elements and for each pseudo-element are
separate. Selector matching still runs on each element. The engine reuses the
cascade and computed base for equal inputs, including the matched rule
sequence, native defaults, parent, inline declarations, font generation,
root metrics, viewport and color preference. It checks pseudo selectors
separately and still applies adjustments such as blockification per node.
Each of the three maps holds at most 512 entries. Sheet and media
rebuilds drop the cached bases and their pseudo styles. CSS image use
is recorded on hits. A box reset alone no longer creates two invisible
nodes on each element. Rules with content bring the resets back into
the cascade (CSS Content 3, section 2).

The log viewer keeps a row for each visible position and changes its
number, level and text when filtering. It stores a lowercase copy per
line. Notes shares search results between its list and empty state.

## Measurements

Windows, headless release builds. The baseline is the benchmark at
`afa70c07` and its log viewer timing test. The runs shared the machine
with other work. Times for repeated operations are medians in ms.
Mount includes layout. The page with no components preset uses the
benchmark's own sheet. The benchmark now times appending separately
from construction.

| Operation | Before | After |
| --- | ---: | ---: |
| Make 50 rows without a preset | 142 | 4.81 |
| Make 50 rows with the browser preset | 148 | 8.87 |
| Make 50 rows with the components preset | 277 | 9.23 |
| Toggle a color class on 1,000 elements and draw | 887 | 18.83 |
| Same with a custom property | 877 | 17.52 |
| Mount 2,000 rows, own sheet | 6,700 | 792 |
| Mount 2,000 rows, components preset | 14,700 | 955 |
| Scroll the full page one step, own sheet | 19.9 | 20.46 |
| Change one text on that page, own sheet | 34 | 37.86 |
| Change one text on that page, components preset | 56 | 43.42 |
| Scroll the windowed list by a row | 8.3 | 5.98 |
| Scroll the windowed list by a page | 47 | 15.42 |
| Change 50 board cells | 30.7 | 26.71 |
| Change every visible log row with a filter key | 96.84 | 10.07 |
| Scroll the log one row | 3.66 | 3.86 |
| Scroll the log one page | 111.88 | 46.34 |
| Append three lines in follow mode | 29.10 | 17.01 |

The first bitmap of the 2,000-row page took 796 ms with the page's own
sheet and 960 ms with the components preset. The second is still close
to a second. Layout took 373 and 326 ms. The preset also took 42 ms in
the frame's style phase. Construction, including synchronous style
changes, accounts for most of the rest. Each row has six elements and
four texts. These headless results do not measure window startup.

The full page's scroll and single-text timings with its own sheet and
the log's one-row scroll were worse in this run. A scroll still walks fragments for sticky and fixed
content and rebuilds hit testing. The frame spent 13.3 ms outside style,
layout and recording. One text change took 28.0 ms of layout and 9.0 ms
of recording. On the board those phases took 10.5 and 15.2 ms. The log's
page step spends 38.9 ms before the frame as rows enter and leave the
window. The filter keeps those rows and spends 3.8 ms in layout. Opening
1,000 notes took 1.15 seconds and an editor key 26 ms in the new test. The
[earlier examples run](2026-12-27-examples-tour.md#cost-of-a-row) used
a different harness.

## Reproduction

Run `cargo bench --locked -p div-components --bench list_costs` with
`-- rows`, `-- class`, `-- page`, `-- list` or `-- board`. Run
`cargo test --locked --release -p log-viewer -p notes -- --ignored --nocapture`
for the examples. For a computed-style comparison, use the same benchmark
sources on both revisions and set `DIV_STYLE_DUMP` to a different output
file for each run. Compare the files byte for byte. The dump contains
the debug fields of ten authored elements in each of three states on
300 generated pages, including carried pseudo styles. This checks
equivalence with the earlier engine. Renderer qualification needs the
separate census.

On Windows the two dumps matched byte for byte across 9,000 style
snapshots (238,935,875 bytes). The earlier build used the same dump
routine on the engine at `afa70c07`. The measurements above use the
release profile with debug information enabled.

## Verification

The first focused run exposed six failures in
`div-engine/tests/authored_property_removal.rs`. Without any stylesheet
the engine must read the live fields of each shorthand directly. Folding
the declarations again restored fields that had been removed. The cache
now uses the original declaration block in that case.

Windows release, 145 passed on rerun, with the two timing tests run
separately. The four library filters passed 5, 13, 32 and 23 tests
respectively. The full suites and the census remain unmeasured here.

```sh
cargo test --locked --release --no-fail-fast -p div-engine -p divui -p div-layout \
  -p div-components -p notes -p log-viewer --features divui/async,divui/testing \
  --bins --test style_reuse --test rule_cascade --test shared_styles \
  --test sibling_rules --test hover_restyle --test hover_follows_style \
  --test style_attribute --test selector_matching --test authored_property_removal \
  --test child_list_layout --test child_edit_restyle --test style_preset \
  --test custom_properties_cascade --test list_rows --test pseudo_elements \
  --test generated_lists --test native_text_style_inheritance --test runtime_style \
  --test style_sheets --test sp18_generated_text_tests --test preset_oracle
cargo test --locked --release -p div-dom --lib shared_styles
cargo test --locked --release -p div-style --lib authored_style
cargo test --locked --release -p div-style --lib property::
cargo test --locked --release -p div-style --lib computed::
python tools/style/generate_properties.py --check
```

## Sources

Original work. CSS Generated Content Level 3, section 2.
