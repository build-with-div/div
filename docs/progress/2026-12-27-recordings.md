# Recordings of four behaviours, and the pointer outside the window (27 December 2026)

Recorded in the pinned Windows Chrome 147. The scripts for the pointer, the changes and the limits write nothing unless
two runs are equal. All four were run again on the same day and gave the same files, after one repair: the pointer
script waited 30 ms after an input, and Chrome's own second look at a resting mouse came before or after that with the
load of the machine. It waits 250 ms now. About one run in 50 of `captured-then-removed` still differs, and then the
script stops.

- `pointer-leave-v1` (47 scenarios, 2312 events): the mouse, a pen and a finger outside the page, with and without a
  button, a capture, a release that never comes, a captor that is removed, hidden or disabled, a cancelled press, and
  a capture that begins or ends outside.
- `cascade-v1` cases `buckets` and `nesting-list`, and `cascade-changes-v1` (25 changes of one attribute).
- `intrinsic-limits-v1` (890 cases): heights and widths with limits, content-based widths, percentages in them,
  `aspect-ratio`, and lines that stretch.

## Right now, and it was not

- **A drag out of the window.** While a button is held the pointer stays with the page: a leave does nothing, the
  captor keeps the events and `:hover`, and without a captor `<html>` gets the moves, the release and the click. The
  rule is in the engine (`route_pointer`, `pointer_leave`), so it is the same on every platform, for a pen and for a
  finger that gave up its capture. As soon as one of two buttons came up, a move outside is a leave.
- **After a release outside** desktop windows send the leave that nothing else reports, unless the mouse is over a popup.
- **A release that never comes** (another program or the compositor took the mouse): the press, the capture and a
  slider's drag end at the next move, without a click. On Windows the key state and the mouse capture tell. X11 always
  sends the release; Wayland's leave during a press says it.
- **`<input type="range">`** captures the pointer for its thumb. The capture ends with the main button's release, also
  while another button is held, and when a script disables the range: then its `change` comes first.
- **A press that ends without a release** doesn't drop text that was dragged in a field, and a list box sends the `input`
  and `change` of what it chose; its options don't follow the mouse any more.
- **`gotpointercapture`** comes after the pointer's boundary events where the captor isn't the hovered element.
- **The secondary button** released outside opens its context menu on `<html>`, after the boundary events, or on the
  captor while a capture lasts.
- **Flex containers.** `max-height` and `min-height` limit a fixed height, and one from `aspect-ratio`, before lines
  break, items flex and children resolve percentages; `max-height: 0` limits; no container is smaller than its border
  and padding; stretched lines all grow by the same amount, from the left or top edge also with `wrap-reverse`. A
  percentage `flex-basis`, so also that of `flex: 1`, counts as `content` in a column that has only a `max-height`: an
  item with `min-height: 0` was 0px high there.

## Named gaps, each listed in its test

- A control that is disabled while it is pressed keeps `:active` and gets a `mouseup`.
- After a context menu opens by mouse, Chrome's element stays `:active` until the next input. Div's doesn't. During a
  capture that lasts, the element under the mouse matches `:hover` for as long, and not the captor.
- `:hover` ignores a pen's capture, and a captor with `display: none`, in Chrome. Div's captor matches it.
- A range that is removed while it is dragged sends a `change` in Chrome, and one that a finger dragged sends its
  `change` after the boundary events. A list box sends its events after the `click` of a release outside.
- The arrows of a number field capture the mouse in Chrome, so the field gets a release outside; in Div `<html>` does.
  Seen in probes only: how often the arrow steps depends on the time.
- An element under a finger matches `:active` in Div, and not in the recording.
- A captor that is removed while the mouse is outside the window takes `:active` from its ancestors in Chrome, except
  from `<html>`. Div's ancestors keep it until the release.
- After a range's thumb is released outside the window, Chrome sends the leave by itself. In Div the same events come
  with the window's leave.
- Div's events have no `relatedTarget`. Chrome's values are recorded but not compared.
- Percentage heights in the content-based width of a wrapping column; the base size that an item with `max-width`
  shrinks from; the automatic minimum height of a column item whose content wraps, and of a container with
  `aspect-ratio`. Seen in probes only: `aspect-ratio` with padding or a border counts from the border box in Div, also
  with `box-sizing: content-box`; `min-content` and `max-content` as a flex container's `min-height` or `max-height`.

The test draws a frame after each input, and compares every scenario's events also as one sequence.

The pages of WPT's css-flexbox at four scales, a subset check and no census: 5,660 comparisons, two pages exact that
were not (`flex-lines_multi-line-wrap-with-column-reverse` and `flex-lines_multi-line-wrap-reverse-column-reverse`, both
at 1.25), none worse. The change to flex layout still needs the census.

Not tried: a real window on either system. The rules for lost releases have unit tests (`mouse_buttons.rs`).

Verify: `pointer_leave_oracle`, `pointer_window_leave`, `cascade_oracle` and `box_layout_oracle` of `divui`,
`mouse_buttons` of `div-platform`. The captures are `tools/qualification/capture_pointer_leave_oracle.py`,
`capture_cascade_oracle.py`, `capture_cascade_changes_oracle.py` and `capture_intrinsic_limits_oracle.py`, with `--chrome`.
