# Motion app — 25 December 2026

- `examples/rust/motion` mounts a native keyframe sequence, interruptible spring toggle, captured drag, reorder/resize transitions and an enter/exit card. It also shows authored CSS keyframes and a hover transition.
- `PresenceFor` and `PresenceShow` retain keyed children and their scopes while callers hold them through an exit. The sample uses `Document::request_animation_frame` to release after the native effect finishes.
- Windows build kit: `test -p motion -p divui --features motion/windows --bin motion --test presence --test css_animations --test css_animations_oracle` passed 8 app, 4 presence, 5 CSS animation, and 3 Chrome oracle tests.
- Windows build kit: `check -p motion --features windows` passed; `run -p motion -- <output.png>` produced a 640×560 headless PNG. No real window, Linux run, full suite, new Chrome capture or pixel comparison.
- The separate `sample-motion` repository was not repinned; its four pixel comparisons and the five historical AutoAnimate frame differences were not rerun. `touch-action` is not enforced by Div, so headless pointer capture tests do not establish native touch scrolling behavior.
- Cleanup: presence reconciliation scans small lists; springs use fixed presets and sampled tracks, and the layout example animates axis-aligned boxes. No shared renderer behavior changed; no existing WPT page or census rerun is needed.

## Sources

Original work. Test expectations use Web Animations (keyframe effect value), CSS Animations Level 1 (keyframes), CSS Transforms Level 1 (interpolation), CSSOM View (bounding client rect), Pointer Events Level 3 (pointer capture), and the damped oscillator equation noted in the app.
