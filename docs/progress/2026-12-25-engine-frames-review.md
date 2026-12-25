# Review of the engine's frame state, 25 December 2026

- What: `rem` keyframes on the document element use its own font size; a new document element font size restyles every tree, detached ones and its siblings included; `rlh`, `rex` and `rch` are the document element's, once scaled; a `::backdrop` rule that starts to match, or a new backdrop style, asks for a frame and moves the box that takes presses; `seek_animation` converts the time at the current scale; a key shows a button as `:active` after its window was away; a decoded canvas source is dropped with the last element that shows the image; `xdg-open` no longer holds the caller for more than a second.
- Evidence: CSS Values 4 (font-relative lengths), CSS Position 4 (`::backdrop`), the window-focus capture (`button_held`, `space_held`).
- Tests: `div-engine --test frame_state`, `--lib canvas_element`; `div-platform --lib shell` with its platform feature. Each engine test failed before its fix.
- Already fixed on `next` before this change: a text control in a closed `details` above scale 1, the backdrop's font-relative lengths and layers, the renderer transform comparison (all in `root_zoom.rs`).
- Gaps: no Chrome capture of Space on a button after the window was away; within one cascade that changes the document element's font family or line height, `rlh`, `rex` and `rch` still use the published ones; a tree beside the document element and before it is restyled with the old `rem` when one cascade covers both.
- Clean-up: `div-platform` does not compile without its platform feature (`WindowIcon`).
