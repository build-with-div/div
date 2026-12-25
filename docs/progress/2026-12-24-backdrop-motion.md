# Backdrop motion

- Top-layer `::backdrop` styles now use the CSS animation and transition sampler with a separate generated target, and publish the sampled style to top-layer paint and hit testing. Leaving the top layer cancels its effects; reopening starts fresh.
- The component dialog fade test is enabled. `divui`'s `backdrop_motion` covers linear start/mid/end samples, a concurrent dialog animation, reduced-motion media, reopening, cancellation, and a backdrop transition.
- The alert-dialog grid test is enabled after the Grid 2 merge. The grid work extends the implicit minor axis before sparse placement (including column-locked items), so the description can occupy the free second-column cell beside the row-spanning media. No grid file or oracle value changed on this branch.
- Needs census: yes, because sampled backdrop styles change paint.

## Sources

Original work. CSS Positioned Layout 4 §3 and §3.2, CSS Animations 1 §2, CSS Easing 1 §2.1, CSS Transitions 1 §3, and the HTML Standard's dialog/top-layer rules. Grid diagnosis: CSS Grid 2 §8.5. No new browser captures.
