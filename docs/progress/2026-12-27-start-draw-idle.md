# Starting, drawing and idling (27 and 28 December 2026)

What a window's app costs, measured without a window, and the largest costs repaired. The numbers are for this record only: release builds on Windows, measured in turn while other builds were running.

- **Tools:** `cargo run --release -p divui --features windows --example window_costs` (`linux` on Linux) drives an app through the calls the window loop makes: the first frame of a list of 10,000 nodes, one text change, scrolling, pointer moves, idle wake-ups and memory. `tools/performance/start_times.py PROGRAM...` times whole processes up to their first frame in a PNG file. Neither opens a window, and neither is a test. What the system does with a finished frame, such as an upload to the graphics card, is not in the times.
- **Repaired:**
  - A scroll went over the whole page to find out whether a transform or a scroll range had changed. A scroll changes neither, so a scrolled frame no longer asks.
  - Every node held a style of its own of 5 kB, and a second one of its kind's defaults. Nodes with equal styles now share one (`div_dom::SharedStyles`). A style is copied when it is written to, as before.
  - A box in the layout result took 1.6 kB, most of it for transforms and sticky boxes that few have. Those parts are now allocated only for the boxes that need them.
  - Five steps after layout went over all boxes to find split boxes, tables, projections or sticky boxes in pages without any. A list of children now remembers what is not in it (`fragment_facts.rs`), so such a step ends at once.
  - The compositor's frame was copied for the presenter. Both now read the same bytes (`div_geometry::PixelBuffer`); the next frame is written in place once the presenter has let go of them.
  - Each pointer move drew a frame. A move after which the page looks and reads the same draws none (`PlatformApplication::is_settled`).
  - On Windows an app laid its page out at scale 1 and again at the monitor's scale once its window opened. One that mounts its view with `App::run` now asks for the primary monitor's scale first. A window that opens on a monitor with another scale still lays out twice, and so does one with a document made before.
  - The map for hit testing, which every scrolled frame makes again, kept hash maps of all boxes, sorted every list of children and copied clips. It now keeps lists by node, sorts only where the paint order differs from the tree's, and uses its memory again.
  - To leave out the rows outside of the window, each recording worked out what all rows can paint. It now remembers that for the rows that did not change (`offscreen/memory.rs`).
  - Two searches of the recording for rare effects go over the nodes' styles first and look at the boxes only if there is such a style.
  - A move onto elements without a hover style of their own asked for a new scene. Now only a style that changed does.
  - A frame that is read back whole is written into the bytes of the last one, once no presenter has them.
  - A pointer that went to another element compared the states of all elements, for sheets with rules like `:hover`. It now compares only the elements it left and entered, and the controls their labels name (`state_restyle.rs`).
  - Noting which nodes changed searched all nodes noted before.

Medians of three runs of each build, in turn; "before" is the branch's base with only the benchmark added.

| 10,000 nodes in 2,000 rows | Before | After |
|---|---|---|
| First frame, page laid out at the window's scale (1) | 805 ms | 719 ms |
| First frame in a window at 1.25 on Windows | 1397 ms (laid out twice) | 807 ms (once) |
| One text change | 50 ms | 25 ms |
| One frame of scrolling | 51 ms | 13 ms |
| Pointer moves to the next row, which has a hover style | 14.6 ms | 3.7 ms |
| Pointer moves within a row | 1.5 ms and a frame | 0.2 ms, no frame |
| Memory with the page | 370 MB | 155 MB |

| Idle, a minute | Before | After |
|---|---|---|
| Still page: wake-ups, frames | 0, 0 | 0, 0 |
| Focused field, whose caret blinks | 105, 105 | 105, 105 |
| Animation, in or far below the window | about 60 a second | about 60 a second |

Whole processes up to their first frame, medians of 20 runs (`hello`) and 40 runs (the gallery) of each build in turn, in millions of processor cycles: `hello` 149 before and 148 after, the components gallery 581 and 590. The runs of one build differ by more than that, so small pages start neither faster nor slower that can be told. `hello` takes about 0.12 s and the gallery about 0.26 s, 21 and 38 MB; most of the time of `hello` is the system's start of a process.

- **Tests:** `crates/div-engine/tests/hover_restyle.rs` moves a pointer over rules with siblings, `:has()` and labels. `crates/divui/tests/scrolled_frames.rs` compares scrolled frames, with their boxes, to new layouts of the same page. `crates/div-engine/tests/shared_styles.rs`, `crates/div-platform/tests/initial_scale.rs` and unit tests of `app.rs`, `box_geometry.rs`, `pixel_buffer.rs`, `shared_styles.rs`, `fragment_facts.rs` and `offscreen/memory.rs` hold the rest. `crates/div-engine/tests/offscreen_paint.rs` compares frames that leave rows out, after scrolls and after changes, to recordings of the whole page. The tests of `div-engine` work out what a remembered row paints, and which states the elements have, once more and compare.
- **Left, by size:**
  - Making the elements is more than half of the first frame of the large page, about 40 µs for each node. A tree that is built from the inside out resolves the styles of all it holds each time it is put into the next element, and once more when it reaches the document. Styles of elements outside of the document could wait until then, but `computed_style` can be read there today.
  - Each resolved node copies and compares its style of 5 kB several times. Rows whose declarations and parents are the same could share the result.
  - A text change in the large page still goes over its boxes for hit testing, and over the 2,000 rows of the list that holds it.
  - An animation outside of the window draws a frame for each refresh of the display, though nothing visible changes. The boxes a transform moves have no known bounds yet, so the frame cannot be left out.
  - A presenter copies or uploads the whole window for each frame, however small the change.
  - Linux gives no scale before a window is open, so an app on a scaled desktop there still lays out twice.
  - The first frame of a real window, with its graphics context, is not measured.

## Sources

Original work.
