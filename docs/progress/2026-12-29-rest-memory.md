# Windows startup and memory at rest, 29 December 2026

## One browser sheet

The largest removable persistent allocation I measured outside drawing was a second set of the browser preset's rules. Each CSS file initialized a static author sheet. The preset then cloned every rule into another static sheet. The generated constructor now appends directly to the user-agent sheet in source order. The ordinary author sheet still calls that constructor on first use. No new cache. The component preset and other users of `StylePreset::BROWSER` save one copy per process, even with several windows. The default `NONE` never built those rules and saves nothing.

The table compares 11 fresh processes per variant in one Windows x64 release build. The diagnostic build temporarily chose either the former clone loop (the reference in `style_preset/browser.rs`) or direct construction at first use, in ABBA order. Median [min, max]. Counts and requested bytes were constant. The app has a heading, a paragraph and a button at 1000 × 800, scale 1.

| Measurement | Clone | Direct |
| --- | ---: | ---: |
| Rust bytes added by preset | 1,273,150 | 942,223 |
| Allocations and reallocations during setup of preset | 16,226 | 14,910 |
| Preset setup, million UI thread cycles | 11.22 [8.48, 14.74] | 10.28 [7.53, 11.99] |
| Preset setup, ms | 3.57 [2.66, 4.64] | 3.43 [2.38, 3.79] |
| Rust bytes live at rest | 4,731,631 | 4,400,704 |
| Private working set, bytes | 10,084,352 [10,022,912, 10,092,544] | 9,748,480 [9,637,888, 9,773,056] |
| Private commit, bytes | 11,116,544 [11,055,104, 11,141,120] | 10,756,096 [10,641,408, 10,788,864] |
| Process creation to RGBA, ms | 32.79 [30.36, 39.47] | 32.41 [30.90, 35.88] |

Separate normal builds, seven launches each, gave the same saving of 330,927 bytes and 1,316 calls. The median private working set went from 10,072,064 to 9,728,000 bytes. Timing was noisy. Even the unchanged default page went from 18.40 [18.01, 19.57] to 29.01 [25.42, 30.92] ms and kept exactly 3,373,225 Rust bytes in both builds. The alternation controls for changes in machine load. It shows less work in sheet setup. It does not establish a whole-app speedup.

## Reproduction

```sh
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --measure --pages --seven --idle
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --measure --browser --seven
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --measure --mixed --pages --seven
cargo test --locked --release -p divui --features startup-timing --test rest_memory -- --window
```

The last command requires a private Windows desktop. Run again with `--software` to isolate presenter differences. Both exit two seconds after the first presentation. The end deadline is the probe's own wakeup. `--seven` launches seven fresh processes. Without either `--window` or `--measure` the probe does nothing. The headless run drives `App::from_document`, mount, resize and the platform render call. The window run uses the same scene in the single-window platform loop. This isolates the document and presenter from app-specific initialization and the multi-window controller.

The timestamps are cumulative microseconds since process creation. `entry` includes loader and runtime startup. `cpu_us` is coarse process CPU time. `cycles` counts cycles on the UI thread. Timings include taking counters and printing earlier lines. The native stages are loop entry, opening, window creation, presenter ready, settings watch and accessibility adapter ready, shown, drawing, RGBA ready, and present returned. Presentation does not measure display scanout. An explicit software run avoids time in a possible failed automatic context attempt.

## Default page, headless, before the font change

Seven fresh launches of the first command above. Median cumulative milliseconds [min, max] and median private bytes. The allocation counter wraps the system allocator and counts requested sizes, including reallocations. The probe's stdout buffer accounts for 1,024 Rust bytes after entry.

| Through | Process ms | Private resident | Private commit |
| --- | ---: | ---: | ---: |
| Entry | 18.88 [13.89, 20.06] | 1,515,520 | 2,166,784 |
| System text settings | 19.49 [14.58, 20.89] | 1,519,616 | 2,166,784 |
| Skia initialization | 19.55 [14.66, 20.98] | 1,531,904 | 2,166,784 |
| System font collection | 21.88 [16.92, 23.21] | 1,654,784 | 2,297,856 |
| Document | 22.40 [17.32, 23.72] | 1,732,608 | 2,371,584 |
| Starting style | 22.43 [17.34, 23.74] | 1,732,608 | 2,371,584 |
| View built | 22.85 [17.68, 24.16] | 1,810,432 | 2,445,312 |
| Mounted, first layout and recording done | 25.92 [20.65, 28.05] | 1,986,560 | 2,674,688 |
| First picture | 29.43 [23.79, 31.20] | 8,421,376 | 9,125,888 |
| After two seconds | 2029.64 [2024.24, 2031.45] | 8,421,376 | 9,125,888 |

Entry to first picture took 31.41 [23.78, 33.13] million thread cycles. Within the engine the style, layout, paint recording and scene medians were 59 [39, 92], 2,541 [1,845, 3,162], 414 [318, 540] and 9 [8, 14] microseconds. Rendering after mount took 3.06 [2.97, 3.87] ms. The largest elapsed interval preceded app code.

All seven runs reported no pending turn, redraw, animation or application deadline. Process CPU time advanced by zero ticks across each two-second sleep. The test checks the decision to sleep. It cannot prove the native event loop stays asleep. The private working set after sleep was 8,409,088 to 8,683,520 bytes, commit 9,117,696 to 9,383,936.

### What stays

Rows use different counters and overlap. A mapped image can have private pages. Committed file-backed ranges from the page walk are not the process commit charge. The walk uses the current process only, after timing. The heap summary is taken before the walk.

| Part | Bytes | Needed at rest? |
| --- | ---: | --- |
| Retained Skia raster | 3,200,000 | Used for tile updates and scrolling |
| RGBA compositor frame | 3,200,000 | Used for damage updates and unchanged redraws. The returned frame shares these pixels |
| Extra tile, accessibility or hit-test images | 0 observed | Tiles describe damage. Hit testing stores geometry. No accessibility request here |
| Presenter or driver allocations | Unmeasured | No native presenter here. Compare the two window runs |
| System collection creation | 592 Rust, about 123,000 additional private resident | Required for text. Windows delegates installed families and fallback to the font manager |
| Font file mappings | 1,048,576 resident, 0 private | Demand paged. Zero registered application font bytes |
| Two font instances and registry state | 10,784 Rust released on dropping fonts | Reusable. Includes shape results. Native cache costs are separate |
| Three shaped strings | 2,966 estimated | Reusable. No separate paragraph bitmap observed |
| First layout transient storage | 1,184,747 peak live Rust, 173,185 after mount | Released. The peak alone does not identify which allocation copied font data |
| User-agent sheet | 0 on default page | Only loaded for the browser preset |
| Document construction including initial style | 46,656 Rust | Retained. Property tables in the binary are included in its image |
| Scope creation and mount prologue | 864 Rust | Root scope retained. No signals created by the view |
| Async executor | 0 | Feature off in these builds and in both examples |
| Process heap | 6,904,248 allocated, 7,270,400 committed | 366,152 difference includes metadata and spare space. Part of this heap is the two frame buffers |
| Main stack | 1,048,576 reserved, 167,936 committed, 143,360 resident | Stack pages grow with calls. The examples reserve 8 MiB each |
| Three other guarded regions | 69,632 committed, 32,768 resident | Approximation for worker stacks. Guard regions are not a thread count |
| Probe executable | 5,488,640 resident, 32,768 private | Code and tables as used |
| Font system mappings | 839,680 resident, 49,152 private | DirectWrite and font cache mappings |
| ICU | 0 separate mappings identified | No Skia ICU data in this build |
| Graphics libraries | 208,896 resident, 122,880 private | Imports are present even before context creation |
| UI Automation library | 413,696 resident, 53,248 private | Imported before any accessibility tree is requested |
| Other images | 8,273,920 resident, 774,144 private | Includes system DLLs |
| Other file mappings | 950,272 resident, 0 private | Shared |

Dropping the app while keeping its document reduced median private residency to 2,019,328 and live Rust bytes to 173,078. This accounts for both frame buffers. The larger native numbers remain unexplained until a window run measures the stages. Neither native target has been verified.

The next large savings need a presentation design. A single immutable frame could own the raster storage while the presenter reads it. Redrawing into it requires sole ownership or copy-on-write and byte-exact channel conversion, scroll damage and popup handling. Retaining the native surface alone and reading back on every exposure would trade space for CPU. Measure software presentation first, and compare automatic context cost with it before trying to overlap document and window creation. Neither drawing nor scheduling changed here.

## First layout without copying static font files

The Rust peak at mount led to a counter around `to_font_data` in the shaping parent constructor. The old call copied the entire stream just to read the index and immediately freed it. HarfBuzz receives tables from an already selected Skia typeface, including for a nonzero member of a collection. It has no collection to select from in that callback. A variable font can encode a named instance in the high bits of the index, so a face with an `fvar` table still uses the original lookup. Font registration and source metadata are unchanged. This helps the first use of static faces, especially large fallback fonts. Reusing a cached parent gains nothing.

Both builds used the direct browser sheet. Seven fresh processes per build and page used `--measure --pages --seven` with the counters enabled. The reference took the same counters without the early return for static fonts. Browser adds `--browser`. Mixed adds `--mixed`, replacing only the paragraph with Latin, Chinese, Arabic and emoji. These are separate batches on a busy system. The copy counts and byte counts isolate the change more reliably than process elapsed time. Times and cycles are medians [min, max].

| Page | Measure | Before | After |
| --- | --- | ---: | ---: |
| Default | Index reads, bytes | 1 × 1,045,956 | 0 |
| | Index lookup, µs | 545 [509, 653] | 0 stream reads |
| | Layout, ms | 1.921 [1.775, 2.546] | 1.387 [1.339, 1.525] |
| | Entry to picture, million UI thread cycles | 24.73 [21.93, 27.32] | 22.03 [21.36, 23.62] |
| | Process creation to picture, ms | 21.389 [18.923, 26.734] | 20.893 [18.653, 22.472] |
| Browser | Index reads, bytes | 2 totaling 2,035,964 | 0 |
| | Index lookup, µs | 1,037 [1,014, 1,155] | 0 stream reads |
| | Layout, ms | 2.734 [2.631, 2.945] | 1.632 [1.538, 2.099] |
| | Entry to picture, million UI thread cycles | 34.78 [32.33, 37.19] | 28.74 [28.17, 34.63] |
| | Process creation to picture, ms | 25.108 [24.045, 27.143] | 21.126 [19.619, 23.766] |
| Mixed | Index reads, bytes | 3 totaling 35,385,048 | 0 |
| | Index lookup, µs | 16,158 [15,252, 16,844] | 0 stream reads |
| | Layout, ms | 22.769 [19.995, 23.330] | 4.434 [4.339, 4.963] |
| | Entry to picture, million UI thread cycles | 93.85 [85.05, 94.82] | 35.02 [33.67, 39.72] |
| | Process creation to picture, ms | 41.456 [39.650, 45.171] | 22.811 [22.308, 25.890] |

| Bytes, median before → after | Default | Browser | Mixed |
| --- | ---: | ---: | ---: |
| Peak live Rust through mount | 1,185,867 → 183,265 | 2,218,801 → 1,214,329 | 21,675,640 → 309,112 |
| Peak live Rust through picture | 3,374,345 unchanged | 4,401,824 unchanged | 21,675,640 → 3,500,192 |
| Resident font file pages | 1,048,576 → 118,784 | 2,039,808 → 229,376 | 35,389,440 → 307,200 |
| Private working set at picture | 8,425,472 unchanged | 9,715,712 → 9,711,616 | 9,986,048 → 9,953,280 |
| Private commit at picture | 9,121,792 → 9,129,984 | 10,731,520 → 10,506,240 | 10,887,168 → 10,973,184 |
| Table bytes returned, both builds | 150,380 | 294,016 | 191,474 |
| Skia strike cache, both builds | 4 strikes, 15,568 | 6 strikes, 17,380 | 8 strikes, 21,874 |

The font file pages are shareable with zero private bytes. Avoiding the copies reduces startup work and peak memory with little effect on private memory at rest. Table bytes count traffic through the callback. The strike cache is reusable and fell to zero after dropping the fonts. A separate seven-run default check with `--idle` found four threads including the main thread each time, no pending app wakeup and zero process CPU ticks over two seconds. The two frames remain the dominant cost. Further savings there need the presentation changes discussed above.

The last idle check had cumulative medians of 12.69 ms at entry, 13.49 at settings, 13.57 at Skia initialization, 15.31 at fonts, 15.62 at starting style, 18.05 at mount and 20.51 [17.29, 24.88] at the picture. After two seconds private residency was 8,421,376 [8,417,280, 8,433,664] bytes and commit 9,125,888 [9,121,792, 9,138,176]. The changing time before entry explains why the two idle batches alone cannot establish a speedup.

## Release executable sizes

`cargo build --locked --release -p hello -p components-gallery --features windows`. No dependency or release profile change. Both release demos again matched the complete first-frame PNG byte for byte after the font change.

| PE file, bytes | Original | Direct sheet | Direct sheet and font change |
| --- | ---: | ---: | ---: |
| hello | 23,455,232 | 23,440,384 | 23,451,136 |
| components-gallery | 28,666,368 | 28,648,448 | 28,660,224 |

To reproduce the attribution, pass `/MAP` with a separate file name to the final MSVC link of each bin (for example with `cargo rustc --locked --release -p hello --features windows -- -C link-arg=/MAP:hello.map`) and run `python tools/performance/link_map.py hello.map components-gallery.map`. These are the ten largest **code** contributions before the change, by adjacent symbol addresses. They include padding, unnamed functions and folded symbols charged to the first alias.

| Rank | hello | Bytes | components-gallery | Bytes |
| ---: | --- | ---: | --- | ---: |
| 1 | Skia archive | 5,267,264 | Skia archive | 5,267,264 |
| 2 | engine | 3,195,216 | engine | 3,255,072 |
| 3 | layout | 2,697,472 | layout | 2,697,424 |
| 4 | style | 1,937,961 | divui | 1,961,888 |
| 5 | divui | 1,865,184 | style | 1,940,479 |
| 6 | paint | 1,772,080 | components | 1,834,208 |
| 7 | text | 399,043 | paint | 1,771,200 |
| 8 | platform | 271,318 | gallery | 1,250,768 |
| 9 | AccessKit Windows | 180,260 | text | 399,123 |
| 10 | DOM | 178,240 | platform | 271,110 |

Total code was 18,842,811 and 22,025,147 bytes. Read-only data was 2,121,104 and 2,889,888. Exception and unwind sections together were 2,359,656 and 3,599,092. Data lacks enough symbols for reliable library attribution. The simple app already omits components and gallery code. Both link general layout and paint, including facilities a static view never requests, through runtime dispatch. Removing those needs a feature design. The archive already excludes Skia text layout and ICU. I found no safely removable duplicate linked table or unused dependency feature among these contributors.

## Exact comparisons

- The two small scenes each matched all 3,200,000 RGBA bytes across builds. Set `DIV_REST_RGBA` to separate output files for the two builds. Both desktop examples rendered headlessly with `DIV_RENDER_PNG` and matched the complete first-frame PNG byte for byte.
- `cargo test --locked --release -p divui --features windows --test rest_pages` with `DIV_REST_BASE` naming a new directory and then `DIV_REST_COMPARE` naming that directory compared all 93 pages in `tests/fidelity/fixtures/accessibility-tree-v1/pages-cases.json`. All matched in raw RGBA, every authored element's computed style debug output and client rects. Directories are relative to the package when not absolute. These are regression comparisons with the prior build, separate from browser oracles.
- `cargo test --locked --release -p divui --features windows --lib style_preset::browser` passed the whole-sheet equality check. `cargo test --locked --release -p div-macros --lib stylesheet_macro` passed five.
- `cargo test --locked --release -p divui --features windows --test rest_pages --test style_preset --test stylesheet_macro --test style_sheets --test ua_defaults_oracle --test ua_form_controls_oracle --test ua_text_sections_oracle --test forced_colors_oracle --test accessibility_tree_oracle --test sheet_semicolons_oracle --test backdrop_stylesheet` passed 41, with two Linux-only forced-color checks not run on Windows.
- Full census and coverage not run. No rendering semantics changed.
- `cargo test --locked --release -p div-platform --features windows,startup-timing --lib desktop::tests::` passed seven headless platform tests. The real window run was not run.

The Linux checks for the sheet change passed 51 tests, including the two forced-color checks. These used an 8 MiB test stack for divui.

```sh
cargo test --locked -p divui --features live-css --test style_preset --test stylesheet_macro --test style_sheets --test live_css --test ua_defaults_oracle --test ua_form_controls_oracle --test ua_text_sections_oracle --test forced_colors_oracle --test rest_pages --test accessibility_tree_oracle
cargo test --locked -p divui --features live-css --lib style_preset::browser
cargo test --locked -p div-macros --lib stylesheet_macro
```

### Font change

All three Windows scenes matched all 3,200,000 RGBA bytes each across the font change. With `DIV_REST_COMPARE` pointing to the saved reference, the same 93 pages matched in pixels, styles and rectangles. The tests below passed 1,196 text tests (one Linux-only fallback test not run on Windows), 17 integration tests, then two more runs with the testing feature for the web-font oracle and page comparison. The new collection test compares the actual HarfBuzz name tables with each selected member of the bundled two-face collection. The variable font test checks that the stream index is preserved.

```sh
cargo test --locked --release -p div-text --lib --tests --no-fail-fast
cargo test --locked --release -p divui --features startup-timing --test rest_pages --test font_face_rule --test native_webfont_fontations --test native_font_source_metadata --test font_relative_units --test native_font_units --test ua_text_sections_oracle --test ua_form_controls_oracle --test ua_defaults_oracle --no-fail-fast
cargo test --locked --release -p divui --features startup-timing,testing --test native_webfont_fontations --test rest_pages -- --nocapture
```

Linux passed 1,200 text tests and 18 integration tests, with none ignored. These included the Linux fallback angle check, both face-index tests, the web-font pixel oracle and the 93-page test. Linux compared two independent documents in the same build. Windows also compared against the saved pre-change output.

```sh
RUST_MIN_STACK=8388608 cargo test --locked -p div-text --lib --tests --no-fail-fast
RUST_MIN_STACK=8388608 cargo test --locked -p divui --features testing --test rest_pages --test native_webfont_fontations --test font_face_rule --test native_font_source_metadata --test font_relative_units --test native_font_units --test ua_text_sections_oracle --test ua_form_controls_oracle --test ua_defaults_oracle --no-fail-fast
```

## Where to continue

Five percent of the default headless private working set is about 421 KB. Even the entire measured gap between allocated and committed process heap bytes was smaller, and part of that gap is allocator metadata. The measured text caches were only tens of KB. Evicting them would impose work on the next redraw. The remaining large allocation under Div's control is the pair of frame buffers.

The private desktop run is needed to locate the remaining native cost. Check the frame dimensions and active backend, then compare `presented` and `idle` across seven launches each with automatic and software presentation. A jump between `window` and `presenter` points to context setup. A jump between `picture` and `presented` points to first presentation, which can include deferred driver work. The automatic path can attempt more than one backend. Check for `fallback_window` before attributing that interval to the selected backend. The headless timings cannot establish a native first-frame time or an idle window's CPU usage.

## Sources

Original work. Existing Div user-agent sheets, page fixtures and test fonts, the Windows process and memory counters, and measurements of these release builds.
