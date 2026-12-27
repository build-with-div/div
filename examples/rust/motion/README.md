# Motion playground

Run `motion` using the `windows` or `linux` feature to open the desktop app.
Without a desktop feature it renders a headless PNG, to `motion.png` by default
or to the path passed as the first argument.

- **Play sequence** runs linked translation and opacity tracks with explicit
  offsets on the document timeline. Press again to restart from the current pose.
- **Toggle spring**, or drag the knob, to see a sampled damped spring. The pointer
  is captured so the knob keeps tracking outside its box; cancelling a drag
  restores the last committed side. The button also works from the keyboard.
- **Rotate list** and **Toggle width** keep the same row elements. Read each
  visual box, mutate the layout, then use a temporary inverse transform to
  animate between old and new boxes. Both actions can interrupt a running move.
- **Toggle message** holds the child scope during exit. A document animation
  frame callback checks the native opacity effect and releases the child once
  it finishes. Reopening the message cancels the old exit and keeps the child.

To adapt the recipe, keep a handle to every owned native effect, read its
current presentation before replacing it, and set the resting value separately
from the animation. Use document frame callbacks for work that must run after
sampling effects, not a platform `Presented` listener or a keep-alive animation.
Check reduced motion when starting an effect; this sample commits the resting
state immediately when motion is reduced. CSS handles the title and button hover.
