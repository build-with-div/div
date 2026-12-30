# Mouse drags near scroll boxes, 29 December 2026

## Selection and scrolling

In `div-engine/src/page_selection.rs` and `page_selection/press_site.rs`, the
nearest caret position and the element that can start autoscroll are separate.
A drag can still extend from an empty block into text. Autoscroll needs a
press on a selectable text run and follows the pressed element's
ancestors. The scroll bar replay previously reported 20 differences at scales
1 and 1.5, including `scrollLeft` going from 0 to 600. Removing those gap
entries now leaves the replay green.

| Pinned Chrome 147 case | Observed behavior |
| --- | --- |
| `scroll-bar-v1/press-content-release-on-bar` | The empty content gets `selectstart`. Dragging to the bar scrolls nothing. |
| `scroll-bar-v1/inert` and `no-pointer-events` | The press beside all text sends `selectstart` to `html`. Neither box scrolls. |
| `text-selection-v1/from-empty-block` and `drag-from-blank` | A caret in the empty element or at the last text position can extend into a range. |
| `text-selection-v1/none-drag` and `cancel-selectstart` | With `user-select: none` there is no `selectstart`. Canceling the event on selectable text also prevents selection. |
| `text-selection-v1/autoscroll` | The held selection keeps scrolling up or down after the last move. The first deltas are −30, 51 and 18 CSS pixels for up, down and down inside the edge. |

The supplementary cases (`scroll-bar-v1/pointer-gaps-*.json`) also check
the selection type, anchor and focus after every input. In
`page_selection/selection_hit.rs`, a press on an empty positioned element
takes its own caret. Moving off it can select a range between two empty
blocks with an empty string. On the root background beside a zero-height
body the caret starts at the first rendered position. Beside an inert
subtree it sits immediately after that subtree.

The `text-beside-line` drag starts at the end of a line and scrolls nothing.
The `text-outside` drag starts on text and scrolls to 600, with no
`scrollend` between frames or on release. The intermediate focus is at
offset 60 on Windows and 59 on Linux in the platform's monospace font.
As in `text_selection_oracle`, Div compares the receiving element for
`selectstart` because its event API has no text-node targets. The recorded
selection endpoints retain the text node and UTF-16 offset.

## Cursor and hit testing

`divui/src/app/scroll_bar_cursor.rs` keeps the arrow while the page or an
open list holds a scroll bar. The headless test first got `Text` over the
page's text while dragging. It now gets `Default` and gets `Text` again
after release. A bar that has lost the pointer no longer counts as held.

`div-engine/src/scroll_bar_press/candidates.rs` checks the viewport's bar
flags and the computed overflow of the hit element before searching layout.
An uncovered bar already hits its owner. Searching ancestors let a bar steal
the press from a fixed child above the thumb. The regression test first saw
no child events, 98 pixels of scrolling and the arrow. It checks for down,
move and up on the child, zero scrolling and the child's crosshair, then
removes the child and checks that the thumb works again.

Windows release, `pointer_move_cost`, over the last of 6,000 one-pixel rows
in a 640 × 6,100 viewport. After 100 warm-up moves, the median time per
`Document::dispatch_pointer_input` across nine batches of 2,000 moves each
was **136.456 µs before and 82.701 µs after**. Batch means ranged from
130.598 to 141.781 µs before and 74.543 to 83.846 µs after. The intermediate
version that also checked ancestors measured 75.668 µs but failed the
fixed-child test. This measures headless dispatch on that page only.

## Verification

At `1ee685849`, 69 integration tests and 8 library tests passed on each
of Windows and Linux, with no failures or ignored tests. Both systems
matched their own Chrome recordings for all ten selection cases and five
middle-button cases at scales 1 and 1.5. The Windows release benchmark
passed before and after. The Linux release benchmark was not run.

For the two debug commands on Linux, replace the feature `windows`
with `linux`, including in `divui/windows`.

```text
cargo test --locked -p divui -p div-engine --features divui/windows,divui/testing --no-fail-fast --test scroll_bar_oracle --test text_selection_oracle --test pointer_events_oracle --test pointer_movement --test drag_drop_oracle --test default_drag_oracle --test wheel_events --test pointer_leave_oracle --test pointer_capture --test wheel_scroll_limits --test pointer_window_leave --test pointer_removed_target --test pointer_destroyed_targets --test text_control_selection --test pointer_move_cost --test field_menu --test active_chain
cargo test --locked -p divui -p div-engine -p div-ffi --features divui/windows,divui/testing --lib --no-fail-fast -- scroll_bar pointer_move native_popup::frames page_selection
cargo test --release --locked -p divui --test pointer_move_cost -- --nocapture
```

## Additional recordings

Replace `CHROME` with the path to Chrome for Testing 147.0.7727.50.
On Windows, run from the checkout root.

```text
python tools/qualification/capture_scroll_bar_oracle.py --pointer-gaps --chrome CHROME --profile-root out/pointer-gaps
```

On Linux, the launcher requires a network namespace with only loopback.

```sh
unshare --user --map-root-user --net bash -c 'ip link set lo up && python3 tools/qualification/capture_scroll_bar_oracle.py --pointer-gaps --chrome "$1" --profile-root out/pointer-gaps' bash "CHROME"
```

The probe checks two runs at 1 and 1.5 and writes
`tests/fidelity/fixtures/scroll-bar-v1/pointer-gaps-{windows,linux}.json`.
Both captures were byte-identical on each platform. All 15 cases agreed at
each scale within each platform. The checked-in files omit formatting
whitespace and retain every recorded value.

## Middle button

In the Windows recording, pressing the track or arrow leaves the offset
at zero. Moving down 20 CSS pixels from the thumb, on or off the bar,
pans to 600 at scale 1 and stays at zero at 1.5. Releasing after a scroll
updates hover and fires `scrollend`. An idle release keeps the box active.
The Windows replay first failed on all five cases and now passes at both
scales. The recording measures settled offsets only. The implementation
in `scroll_bar_press/middle.rs` uses the pointer displacement per frame
and enables panning at native scale. The speed, movement threshold and
other zoom levels remain unverified. Run the capture command with
`--middle-pan` in place of `--pointer-gaps` for more distances.

On Linux a middle drag on the thumb scrolls 98 CSS pixels at both scales.
The arrow reaches 600. The horizontal and vertical track presses move to
595 then drag to 498 at scale 1, and to about 593.333 then 496 at 1.5.
All five cases first stayed at zero in Div and missed `scrollend` on release.
The Linux middle button now uses the same thumb capture and arrow repeat as
the main button. A track press centres the thumb. For the return drag,
`scroll_bar_press/thumb_drag.rs` counts whole device pixels of displacement
from that jump. The recorded displacements are 97 and 146 device pixels.
The replay uses round-trip JSON parsing to compare the fractional CSS
offset exactly.

The unrelated gaps in the [scroll bar record](2026-12-29-scroll-bars.md)
remain open.

## Sources

Original work. Existing pinned Chrome 147.0.7727.50 fixtures under
`tests/fidelity/fixtures/` named above, plus the pointer, drag and wheel
replays in the verification commands. The arrow during a drag is not in the
recordings, which hold no cursor.
