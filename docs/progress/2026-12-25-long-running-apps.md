# Long-running apps — 25 December 2026

- Text replacement retires listeners and image state from invalidated descendants. Explicit node removal also releases image state and cancels unneeded loads instead of waiting for a later registry sweep.
- Headless `testing::LifecycleCounts` exposes engine, reactive, listener and image/cache counts. The soak measures a repeated working set, not an unbounded workload or process RSS.
- Windows `div.py cargo resilience test -p divui --features testing,windows --test long_running`: 2 passed. The 10,000 mount/render/unmount cycles included a listener, signal/effect-driven text, an image and a cancelled timer each time; counts stayed flat after warmup. Test target took 39.40 s on the shared host.
- Add the release soak to CI. CSS `url()` resources and arbitrarily large live working sets are outside the soak.

## Sources

Original work. DOM Standard §4.2.3 (removal), and Div's `remove`, `dispose_scope` and `spawn_local` contracts for object lifetimes.

Windows release: `div.py cargo resilience test --release -p divui --features testing --test long_running`: 2 passed, including the 10,000-cycle soak. Test target took 6.03 s on the shared host. Separate 10,000-row teardown timing not run.
