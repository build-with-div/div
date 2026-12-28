# Starting, drawing and idling (27 December 2026)

What a window's app costs, measured without a window, and the largest costs repaired. The numbers are for this record only: one Windows 11 machine with other builds running, release builds, one after the other.

- **Tools:** `cargo run --release -p divui --features windows --example window_costs` (`linux` on Linux) drives an app through the calls the window loop makes: the first frame of a list of 10,000 nodes, one text change, scrolling, pointer moves, idle wake-ups and memory. `tools/performance/start_times.py PROGRAM...` times whole processes up to their first frame in a PNG file. Neither opens a window, and neither is a test. What the system does with a finished frame, such as an upload to the graphics card, is not in the times.
- **Repaired:**
  - A scroll went over the whole page to find out whether a transform or a scroll range had changed. A scroll changes neither, so a scrolled frame no longer asks.
  - Every node held a style of its own of 5 kB, and a second one of its kind's defaults. Nodes with equal styles now share one (`div_dom::SharedStyles`). A style is copied when it is written to, as before.
  - A box in the layout result took 1.6 kB, most of it for transforms and sticky boxes that few have. Those parts are now allocated only for the boxes that need them.
  - Five steps after layout went over all boxes to find split boxes, tables, projections or sticky boxes in pages without any. A list of children now remembers what is not in it (`fragment_facts.rs`), so such a step ends at once.
  - The compositor's frame was copied for the presenter. Both now read the same bytes (`div_geometry::PixelBuffer`); the next frame is written in place once the presenter has let go of them.
  - Each pointer move drew a frame. A move after which the page looks and reads the same draws none (`PlatformApplication::is_settled`).
  - On Windows an app laid its page out at scale 1 and again at the monitor's scale once its window opened. It now asks for the primary monitor's scale first. A window that opens on a monitor with another scale still lays out twice.
  - The map for hit testing, which every scrolled frame makes again, kept hash maps of all boxes, sorted every list of children and copied clips. It now keeps lists by node, sorts only where the paint order differs from the tree's, and uses its memory again.
  - To leave out the rows outside of the window, each recording worked out what all rows can paint. It now remembers that for the rows that did not change (`offscreen/memory.rs`).
  - Two searches of the recording for rare effects go over the nodes' styles first and look at the boxes only if there is such a style.
  - A pointer that went to another element compared the states of all elements, for sheets with rules like `:hover`. It now compares only the elements it left and entered, and the controls their labels name (`state_restyle.rs`).
  - Noting which nodes changed searched all nodes noted before.

NUMBERS

- **Tests:** `crates/divui/tests/scrolled_frames.rs` compares scrolled frames, with their boxes, to new layouts of the same page. `crates/div-engine/tests/shared_styles.rs`, `crates/div-platform/tests/initial_scale.rs` and unit tests of `app.rs`, `box_geometry.rs`, `pixel_buffer.rs`, `shared_styles.rs`, `fragment_facts.rs` and `offscreen/memory.rs` hold the rest. `crates/div-engine/tests/offscreen_paint.rs` compares frames that leave rows out, after scrolls and after changes, to recordings of the whole page. The tests of `div-engine` work out what a remembered row paints, and which states the elements have, once more and compare.
- **Left, by size:**
  - A text change in a page of 10,000 nodes goes over all its boxes several times in layout, though it lays out only the changed ones. That is most of its time.
  - A scrolled frame still collects the boxes of the whole page for hit testing, and looks at every row to leave out those outside of the window.
  - An animation outside of the window draws a frame for each refresh of the display, though nothing visible changes.
  - Linux gives no scale before a window is open, so an app on a scaled desktop there still lays out twice.
  - The first frame of a real window, with its graphics context, is not measured.

## Sources

Original work.
