# Popups without a flash, 30 December 2026

Dialogs and menus could flash as they opened or closed. There were three
causes, and one more jump at the end of an opening.

1. **The dark layer behind a dialog came back.** shadcn's overlay is an element
   of its own, which goes when its 150 ms fade ends. In Div it is the dialog's
   `::backdrop`, which stays as long as the dialog: 200 ms, or 300 ms for a
   sheet. For the time in between it was drawn in full again. The closing
   animations in `crates/div-components/src/motion.rs` now have `forwards`, so
   that a part keeps its last frame until it is gone.
2. **A popup started its opening again.** To measure a popup without its opening
   zoom, `crates/div-components/src/primitives/popup.rs` switched the animation
   off and on, which starts it from its first frame. Every scroll event on the
   page placed the popup again. Beside a log that follows its last line, a menu
   started twice; beside a list that scrolled on every frame, it stayed
   invisible until the scrolling ended. Now the size is worked out from the
   transform, the animation goes on, and a scroll places a popup again only if
   its trigger moved.
3. **A popup changed the window's renderer.** In `Auto`, a few frames of a fade
   were enough to start Vulkan, or a device made ready by earlier scrolling
   was first used when a menu opened. Vulkan then drew the whole window again,
   with slightly different text edges. Now the work has to go on for 0.4
   seconds, longer than a popup takes, and a device that is ready is first used
   in the middle of such work. A repaint of over 8 ms that covers a quarter of
   the window still counts at once, so a dialog in a very large window can
   still change the renderer, once.

Popups beside a trigger now start on a whole device pixel. Before, their text
moved by up to half a pixel when the opening zoom ended.

## Checks

`examples/rust/components-gallery/src/tests/popup_frames.rs` opens and closes
eleven kinds of popup frame by frame, with uneven frame times, once on a quiet
page and once beside a list that scrolls on every frame. Opacity, size and
place may only go one way, and so may the page behind a dialog. With the code
from before, both tests fail: all three kinds of dialog flash, and every menu,
list and popover stays invisible while the list scrolls.

`crates/div-platform/src/desktop/window_drawing/vulkan/cost.rs` checks that
fades of 200 ms with pauses never change the renderer, and that the same work
without a pause does after 0.4 seconds.
