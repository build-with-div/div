# Animation target index — 25 December 2026

- Index effects by generation-bearing target, and index progress timelines separately. Compositing and cancellation retain their old order. A document-timeline start meeting a pending restyle samples without publishing an intermediate cascade.
- Windows new tests: `div.py cargo resilience test -p div-engine --test targeted_sampling indexed_effects` (2 passed); `div.py cargo resilience test -p div-engine --test animation_timeline_reassignment progress_sampling_follows_the_currently_bound_timeline` (1 passed).
- No 100/1,000-target timings or pixel comparison run. Needs census: animation cascade timing changed. Scroll/view timeline starts can still require both a layout update and another style pass.

## Sources

Original work. Web Animations §5.4 (effect stacking); Scroll Animations §2.1 (timeline progress); RFC 0006 B (one targeted style pass).
