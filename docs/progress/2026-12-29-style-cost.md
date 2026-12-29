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

The first lookup used just the first inline length or color. When every
row began with `top: auto`, their different `bottom` offsets competed
for one entry. Changing the classes of the visible rows alone then took
11 ms. The lookup now includes lengths, colors and numbers throughout
the inline declarations, including the style attribute. A hit still
requires equality of the full declarations.

The log viewer stores a lowercase copy of each line. It keys visible
positions from the end in Follow mode and from the start otherwise.
Filtering updates the number, level, text and accessible position.
The rows are in normal flow between two spacers. Only the spacers need
inline heights. A new result count used to change the parent style of
every row, and each row had a different inline offset. Even with the
improved cache, the first search in Follow mode then took 28 ms.
Notes shares search results between its list and empty state.

## Measurements

Windows, headless release builds. The baseline is the benchmark at
`afa70c07` and its log viewer timing test. The runs shared the machine
with other work. Times for repeated operations are medians in ms.
The page, list, board, class and construction results are from
`a0dd01e0`. The last four rows are from `11704a10`.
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
| Alternate the log filter between WARN and INFO | 96.84 | 11.53 |
| Scroll the log one row | 3.66 | 3.12 |
| Scroll the log one page | 111.88 | 13.92 |
| Append three lines in follow mode | 29.10 | 7.90 |

The first bitmap of the 2,000-row page took 796 ms with the page's own
sheet and 960 ms with the components preset. The second is still close
to a second. Layout took 373 and 326 ms. The preset also took 42 ms in
the frame's style phase. Construction, including synchronous style
changes, accounts for most of the rest. Each row has six elements and
four texts. These headless results do not measure window startup.

The full page's scroll and single-text timings with its own sheet
were worse in this run. A scroll still walks fragments for sticky and
fixed content and rebuilds hit testing. The frame spent 13.3 ms outside
style, layout and recording. One text change took 28.0 ms of layout and
9.0 ms of recording. On the board those phases took 10.5 and 15.2 ms.
The log's page step spends 6.9 ms before the frame as rows enter and
leave the window. The direct filter change keeps those rows. Opening
1,000 notes took 1.15 seconds and an editor key 26 ms in the new test. The
[earlier examples run](2026-12-27-examples-tour.md#cost-of-a-row) used
a different harness.

### Typing in the log viewer

The WARN and INFO comparison sets the query directly with Follow off.
The second test uses key events in the search field and includes the
next frame. Typing `w` takes the log from 100,000 lines to 2,000 and
Backspace restores it. Each median includes 21 samples.

| Key | Follow | Median at `a0dd01e0` | Median at `11704a10` | First at `11704a10` |
| --- | --- | ---: | ---: | ---: |
| w | Off | 7.36 | 11.06 | 21.61 |
| Backspace | Off | 6.87 | 10.04 | 10.94 |
| w | On | 38.06 | 11.07 | 16.78 |
| Backspace | On | 59.21 | 8.62 | 10.23 |

The medians meet 16 ms. The first search still exceeded it in both
modes. The rows need new text and layout on each search. With Follow
off, median layout and recording for `w` went from 2.2 and 1.4 ms in
the positioned version to 5.0 and 2.0 ms in flow. A second run timed
the first key's phases. With Follow on, the first search took 17.22 ms,
including 8.25 ms in layout and 3.66 ms in recording. Those two phases
accounted for 4.82 ms of the gap to the 10.73 ms median. Style took
0.22 ms on the first key and 0.19 ms at the median. With Follow off,
the first search took 18.03 ms and the median was 12.82 ms.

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

On Windows the dumps at `afa70c07` and `a0dd01e0` matched byte for byte
across 9,000 style snapshots (238,935,875 bytes). The build queue
refused the follow-up dump via `test --bench list_costs` in fast mode.
The measurements above use the release profile with debug information
enabled.

Set `DIV_ROW_PICTURES` to a file prefix for the log timing test.
The six PNGs matched byte for byte on Windows before and after moving
the rows into normal flow. They cover the start, middle and end, a
filter and a wide line before and after horizontal scrolling.

## Verification

The first focused run exposed six failures in
`div-engine/tests/authored_property_removal.rs`. Without any stylesheet
the engine must read the live fields of each shorthand directly. Folding
the declarations again restored fields that had been removed. The cache
now uses the original declaration block in that case.

Windows used release mode and Linux used debug mode (omit `--release`).
The focused results were the same on both systems.

| Revision | Integration and example tests | Library tests | Total passed per system |
| --- | ---: | ---: | ---: |
| `a0dd01e0` | 145 | 73 in div-dom and div-style | 218 |
| `11704a10` | 146 | 1 in div-engine | 147 |

Both revisions passed the first command below. The follow-up added
the test that the last row keeps its identity and updates its accessible
position when filtering in Follow mode. The engine test checks that
different offsets after a common first declaration use different cache
entries. Both revisions excluded two ignored timing tests from these
counts. Timings were collected separately on Windows. The full suites
and the census were not run.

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
cargo test --locked --release -p div-engine --lib rule_cascade::reuse
cargo test --locked --release -p div-dom --lib shared_styles
cargo test --locked --release -p div-style --lib authored_style
cargo test --locked --release -p div-style --lib property::
cargo test --locked --release -p div-style --lib computed::
python tools/style/generate_properties.py --check
```

## Sources

Original work. CSS Generated Content Level 3, section 2.
