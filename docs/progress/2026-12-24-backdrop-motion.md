# Backdrop motion

- Top-layer `::backdrop` styles now use the CSS animation and transition sampler with a separate generated target, and publish the sampled style to top-layer paint and hit testing. Leaving the top layer cancels its effects; reopening starts fresh.
- The component dialog fade test is enabled. `divui`'s `backdrop_motion` covers linear start/mid/end samples, a concurrent dialog animation, reduced-motion media, reopening, cancellation, and a backdrop transition.
- The alert-dialog grid test stays ignored: the parallel Grid 2 work extends the implicit minor axis before sparse placement (including column-locked items). No grid file or oracle value changed here.
- Needs census: yes, because sampled backdrop styles change paint.

## Sources

Original work. CSS Positioned Layout 4 §3 and §3.2, CSS Animations 1 §2, CSS Easing 1 §2.1, CSS Transitions 1 §3, and the HTML Standard's dialog/top-layer rules. Grid diagnosis: CSS Grid 2 §8.5. No new browser captures.
