# Storage for signals, effects and scopes

1 January 2027. Framework track.

## What a subscription retains

The reactive graph often has one signal with one subscriber and an
effect with one source. Those ids now fit inside the owner. In
`crates/divui/src/runtime/ids.rs`, additional readers keep their
creation order. A binding can unsubscribe and subscribe again without
moving ahead of a reader created earlier. Source ids retain read
order. A larger set still uses the ordered tree.

In `runtime/arena.rs` each key keeps the full 64-bit serial number and
a one-based position. An old handle cannot name a later value in the
same slot. Pages of 128 slots allow the runtime to release empty
pages while a newer scope stays alive. It keeps one vacant page for
reuse and releases the large arena when its final value leaves.

In `runtime.rs`, common scopes acquire cleanup, context and pending
view storage on demand. A signal read can follow one dependency
without allocating a traversal stack. Disposal disconnects sources
before dropping the objects that can run user code. Callback, value
and scope drop order still matters, including for reentrant calls.
`reactive_context.rs` accesses the optional scope storage. The
public signal, effect and scope APIs are unchanged.

## Measurements before integration

I measured two local builds of Div at `fa2326d678` on Windows ARM64.
Only the four files above changed in this comparison. Each process took
8,192 entries through five cycles of
mounting, eight batches of updates and disposal. The results below
are medians across six paired launches for memory and ten for timing.
The timing build omits the allocation counter. Both versions checked
the same observable results.

One test creates a scope, a signal and a subscribing effect for
each row. Live Rust allocations fell from 10.375 to
3.976 MB (61.7%). Private working set fell from 18.051 to 7.582 MB
(58.0%). With a later scope kept alive, the Rust bytes left after
removing the large group fell from 8.587 to 0.235 MB (97.3%).
These counters describe the reactive runtime in isolation. They
exclude a document and rendering surfaces.

| Operation on 8,192 rows | Before ms | After ms |
| --- | ---: | ---: |
| Mount | 3.047 | 2.458 |
| Batch | 2.636 | 1.847 |
| Remove | 4.164 | 1.363 |

Creating 8,192 bare signals took 0.300 ms, up from 0.217. A batch
of writes to those signals took 0.297 ms, down from 0.401.

### A rendered list

A separate benchmark measured 2,048 mounted rows, including those
outside the viewport. Each of eight process pairs ran three mounts
with ten updates per mount. The columns show the original and revised
versions, then the relative change. The first bitmap with paired
bindings took 5.5% longer. The median update for single bindings
also took 3.2% longer. This workload includes the cost of the rest
of the framework.

| Workload | Live MB | Private MB | Peak live MB | Live MB after removal |
|---|---:|---:|---:|---:|
| single | 20.63 → 18.77 (-9.1%) | 33.29 → 31.60 (-5.1%) | 23.69 → 21.25 (-10.3%) | 9.19 → 7.20 (-21.7%) |
| pair | 21.99 → 19.53 (-11.2%) | 36.04 → 33.10 (-8.2%) | 25.69 → 22.01 (-14.3%) | 10.13 → 7.20 (-28.9%) |
| memo | 22.85 → 20.29 (-11.2%) | 37.12 → 34.30 (-7.6%) | 26.44 → 22.77 (-13.9%) | 10.30 → 7.22 (-29.9%) |

| Workload | First bitmap ms | Write ms | Update ms | Remove ms |
|---|---:|---:|---:|---:|
| single | 36.904 → 36.999 (+0.3%) | 0.173 → 0.136 (-21.6%) | 3.443 → 3.553 (+3.2%) | 8.748 → 7.912 (-9.6%) |
| pair | 35.792 → 37.760 (+5.5%) | 0.665 → 0.528 (-20.6%) | 4.478 → 4.302 (-3.9%) | 9.409 → 8.162 (-13.3%) |
| memo | 41.481 → 40.863 (-1.5%) | 0.774 → 0.732 (-5.4%) | 4.816 → 4.814 (-0.0%) | 11.004 → 9.565 (-13.1%) |

The timing and allocation drivers are private development probes.
These measurements precede the current branch and do not include
unrelated engine changes since that revision.

## Verification on this branch

I ran these checks on Windows ARM64 with the changes on
`37167f8ac3`, using the Vulkan Skia archive and a 4 MiB
Rust test stack. Each row is a separate run. Some tests run in
more than one configuration.

| Run | Test binaries | Passed | Ignored |
| --- | ---: | ---: | ---: |
| Default release library | 1 | 218 | 1 |
| Windows release with tasks and integration tests | 30 | 456 | 1 |
| Debug with tasks and focused integration tests | 7 | 302 | 1 |

The release run with `DIV_REST_COMPARE` pointing at the original
`23051844` pages matched all 93 fixtures. Clippy reported no new
findings on the changed lines. The frozen native ABI, source check,
repository audit and licensing notices passed.
Seven local reactive workloads also passed the ownership and disposal checks.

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
