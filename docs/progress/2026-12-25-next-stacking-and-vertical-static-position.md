# Flex/grid stacking ownership and vertical RTL static positions — 25 December 2026

- `bbe2dc09` added a positioned/overflow stacking collection pass. It could take a z-auto ancestor separately from the flex pass that took its positive-z descendant, and could descend through a retained native transform. The flex negative pass also walked past item effects.
- Flex and grid use the shared stacking collection with ancestor claims and effect/clip boundaries. Nested negative children are painted inside their owning effect; a flex early paint claims its entries through the child traversal.
- `bbe2dc09` also introduced content sizing for vertical positioned boxes. On Linux the new 32.015625px height exposed a static cursor computed from two separately snapped advances (32.03125px) instead of the actual visual insertion boundary. Use the bidi-ordered advances on the mirrored vertical RTL path and leave fit-content sizing intact.
- Evidence: CSS Flexbox §5.4, Grid §6.5, CSS 2.2 Appendix E and §11.1.1, CSS Compositing §8, and the existing `worse_than_main` reduction of `css-position/static-position/vlr-rtl-rtl.html`.
- New paint regressions cover grid transforms, both nestings of flex/grid, and negative-z paint under transform, opacity and overflow. Existing assertions are unchanged.

- Merge with `next`: the ownership rule stopped at every column and clip, which lost five css_break pages (`flexbox_multi-line-column-flex-fragmentation-031`, `-032`, `out-of-flow-in-multicolumn-098`, `-104`, `table_break-before-second-row`). Negative boxes leave their column and an opaque clipping box again, and a clipping column keeps its positioned boxes. Three tests in `stacking_ownership.rs` cover it.

## Sources

Original work.

The first three-area subset exposed 12 lost comparisons on three flex pages. Their negative static items escaped the flex negative phase, or their positive static items painted outside the established flex phase. Restoring that phase split made all 12 comparisons exact on a focused rerun.
