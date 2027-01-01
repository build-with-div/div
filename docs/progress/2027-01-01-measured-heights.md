# Storage for measured virtual rows

1 January 2027. Framework track.

## How measured rows are stored

A virtual list estimates the space for unseen rows. When many rows
have been seen, a tree entry per measurement can cost more than the
visible content. The change stays inside
`crates/divui/src/virtual_list/heights.rs`.

Rows start in an ordered map. A run of 16 new measurements in the
same 256-row block moves that block into three vectors. One stores
the offsets within the block and another stores the keys. The third
stores heights only once a measurement differs from the estimate.
Isolated measurements can remain in the map. When keys move, the
two sets of measurements are visited in increasing row order.

An integral estimate with no corrections permits direct lookup when
the total is below 2⁵³ and each start is an exact integer in `f64`. A check against the row start corrects a division rounded up
from just before a boundary. Fractional estimates and variable rows
keep the original order of additions. Tests cover both forms of
storage, changing row keys, fractional offsets and the neighboring
representable value at a row boundary.

## Measurements before integration

I compiled the original file at `fa2326d678` and the candidate as
local Windows ARM64 Rust programs. The production portion matches
this change. A separate test compared the old and new results through
measurement, lookup and edits, including the sequence of key lookups.
It passed across eight estimates and 13 initial list sizes.

These private microbenchmarks measure the height index alone. They
use a 56 pixel estimate, integer keys and 500,000 possible rows, or
1,024 for the small list. Variable heights add a multiple of 0.375
pixels. Each cell shows the original and candidate medians across
eight alternating process pairs. Separate memory and timing runs
produced the same counts and checksums for each workload.

### Memory in decimal MB

Rust and private process memory are increases from the starting
sample to the end of measurement. Peak counts Rust allocations
through a later insertion of 23 rows at the front.

| Case | Measured | Live Rust | Private | Peak Rust |
| --- | ---: | ---: | ---: | ---: |
| All at estimate | 500,000 | 24.476 → 4.797 | 25.735 → 5.272 | 24.479 → 4.804 |
| Varying | 500,000 | 24.493 → 8.813 | 25.764 → 9.325 | 24.495 → 8.822 |
| Every 31st | 16,130 | 0.807 → 0.807 | 1.012 → 1.010 | 0.808 → 0.808 |
| Every 269th | 1,859 | 0.108 → 0.108 | 0.143 → 0.143 | 0.110 → 0.110 |
| Small list | 1,024 | 0.051 → 0.020 | 0.061 → 0.033 | 0.053 → 0.026 |

### Time in ms

The query column covers 8,192 sets of row start, reverse lookup and
height queries. The last column covers reindexing after the insertion.
The sparse cases have similar memory costs. Writing every 31st
measurement took about 1.7% longer.

| Case | Measured | Write | Query | Reindex |
| --- | ---: | ---: | ---: | ---: |
| All at estimate | 500,000 | 47.753 → 21.985 | 66.409 → 0.683 | 46.651 → 21.955 |
| Varying | 500,000 | 44.944 → 27.512 | 71.117 → 21.633 | 47.480 → 25.096 |
| Every 31st | 16,130 | 1.455 → 1.479 | 38.245 → 21.820 | 1.628 → 1.526 |
| Every 269th | 1,859 | 0.189 → 0.186 | 29.727 → 20.565 | 0.170 → 0.162 |
| Small list | 1,024 | 0.116 → 0.047 | 10.548 → 1.879 | 0.093 → 0.048 |

These measurements describe a private experiment before integration.
They do not measure full-window memory or frame time.

## Verification on this branch

I ran these checks on Windows ARM64 with the changes on
`6f6e926e8f`, using the Vulkan Skia archive and a 4 MiB
Rust test stack. Each row is a separate run. Some tests run in
more than one configuration.

| Run | Test binaries | Passed | Ignored |
| --- | ---: | ---: | ---: |
| Default release library | 1 | 221 | 1 |
| Windows release with tasks and integration tests | 30 | 459 | 1 |
| Debug with tasks and focused integration tests | 7 | 305 | 1 |

The release run with `DIV_REST_COMPARE` pointing at the original
`23051844` pages matched all 93 fixtures. Clippy reported no new
findings on the changed lines. The frozen native ABI, source check,
repository audit and licensing notices passed.

```text
cargo test --locked --offline -p divui --release --lib --no-fail-fast
cargo test --locked --offline -p divui --release --lib --features startup-timing,testing --no-fail-fast --test component_events --test component_props --test component_scope --test document_root_oracle --test dom_nodes_oracle --test effect_document --test generated_lists --test list_rows --test listener_options --test print_oracle --test reactive_ownership --test reactive_reentrancy --test rest_pages --test runtime_regressions --test runtime_style --test scrolled_frames --test tasks --test text_child_ownership --test view_attributes --test view_children --test virtual_list --test generated_lists_oracle --test keyboard_scroll_oracle --test list_markers --test list_rows_oracle --test native_fieldset_scroll_owner --test fixed_in_scrolled_page --test scroll_metrics_oracle --test select_list_box_paint
cargo test --locked --offline -p divui --release --features startup-timing,testing --test rest_pages -- --nocapture
cargo test --locked --offline -p divui --features testing --lib --no-fail-fast --test component_scope --test effect_document --test reactive_ownership --test reactive_reentrancy --test runtime_regressions --test virtual_list
cargo clippy --locked --offline -p divui --release --lib --features startup-timing,testing --tests --message-format short
python tools/release/build_v02_linux.py --verify-source
python tools/accountability/audit.py --repository-only
python tools/licensing/generate_notices.py --check
```

These local results cover the listed framework paths. Renderer
and release qualification require separate evidence.

## Sources

Original Div implementation and tests. No new dependencies or third-party source.
