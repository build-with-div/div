# Recordings of four behaviours, and the pointer outside the window (27 December 2026)

Recorded in the pinned Windows Chrome 147. The scripts for the pointer, the changes and the limits write nothing unless
two runs are equal. All four were run again on the same day and gave the same files, after one repair: the pointer
script waited 30 ms after an input, and Chrome's own second look at a resting mouse came before or after that with the
load of the machine. It waits 250 ms now. About one run in 50 of `captured-then-removed` still differs, and then the
script stops.

- `pointer-leave-v1` (27 scenarios, 1313 events): the mouse, a pen and a finger outside the page, with and without a
  button, a capture, a release that never comes, and a captor that is removed or disabled.
- `cascade-v1` cases `buckets` and `nesting-list`, and `cascade-changes-v1` (25 changes of one attribute).
- `intrinsic-limits-v1` (767 cases): heights and widths with limits, content-based widths, percentages in them,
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
- **`<input type="range">`** captures the pointer for its thumb.
- **The secondary button** released outside opens its context menu on `<html>`, after the boundary events.
- **Flex containers.** `max-height` and `min-height` limit a fixed height, and one from `aspect-ratio`, before lines
  break, items flex and children resolve percentages; `max-height: 0` limits; no container is smaller than its border
  and padding; stretched lines all grow by the same amount.

## Named gaps, each listed in its test

- A control that is disabled while it is pressed keeps `:active` and gets a `mouseup`.
- After a context menu opens by mouse, Chrome's element stays `:active` until the next input. Div's doesn't.
- An element under a finger matches `:active` in Div, and not in the recording.
- A captor that is removed while the mouse is outside the window takes `:active` from its ancestors in Chrome, except
  from `<html>`. Div's ancestors keep it until the release.
- After a range's thumb is released outside the window, Chrome sends the leave by itself. In Div the same events come
  with the window's leave.
- Div's events have no `relatedTarget`. Chrome's values are recorded but not compared.
- Percentage heights in the content-based width of a wrapping column; the base size that an item with `max-width`
  shrinks from; the automatic minimum height of a column item whose content wraps, and of a column with `aspect-ratio`.

The test draws a frame after each input, and compares every scenario's events also as one sequence.

The pages of WPT's css-flexbox at four scales, a subset check and no census: 5,660 comparisons, one page exact that was
not (`flex-lines_multi-line-wrap-with-column-reverse` at 1.25), none worse. The change to flex layout still needs the
census.

Not tried: a real window on either system. The rules for lost releases have unit tests (`mouse_buttons.rs`).

Verify: `pointer_leave_oracle`, `pointer_window_leave`, `cascade_oracle` and `box_layout_oracle` of `divui`,
`mouse_buttons` of `div-platform`. The captures are `tools/qualification/capture_pointer_leave_oracle.py`,
`capture_cascade_oracle.py`, `capture_cascade_changes_oracle.py` and `capture_intrinsic_limits_oracle.py`, with `--chrome`.
