# item-paint-order-v1

Which box pinned Chromium shows on top in 414 grids, flex containers and
blocks whose children lie on each other: items, relatively positioned items
and absolutely positioned boxes, with and without `order`. A result
(`rects`) is the index of the box in the tree, in document order, counted from
the container. The native test `crates/divui/tests/item_paint_order_oracle.rs`
builds the same trees and compares the painted box and the hit-tested one.

## Provenance

- Chromium: the pinned Linux Chrome-for-Testing 147.0.7727.50 (binary sha256
  `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`), device
  scale 1, a 640x480 viewport.
- Script: `tools/qualification/capture_item_paint_order_oracle.py` (sha256
  `ca86c0876788a6160795c75588e617c6d98640264e7a93edb425f66553bf2da6`), which
  holds the cases and uses `capture_grid_layout_oracle.py`.
- Runs: twice on 25 December 2026, in a network namespace with only the
  loopback interface. The two results were the same bytes (sha256
  `93d824937428c14601311875da1cb6c9e64faccab62893c100c39cd0c0b819ef`).

The cases are original. To record them again:

```bash
python3 tools/qualification/capture_item_paint_order_oracle.py --chrome <pinned chrome>
```
