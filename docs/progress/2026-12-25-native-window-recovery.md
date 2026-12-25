# Native window recovery — 25 December 2026

- Report recoverable event, key, menu, render and task failures without exiting the event loop; route per-window reports to `Document::on_error` for a Rust app. Ignore stale and unsupported accessibility actions.
- Skip zero-sized surfaces and stale frames, resync the viewport and retry without switching backends. Discarded frames invalidate partial presentation damage. Window/loop initialization and three consecutive failures on the last presentation backend remain fatal.
- Windows headless: `div.py cargo resilience test -p div-platform --features windows --lib window_recovery` (3 passed); `div.py cargo resilience test -p divui --features async,windows,menu --test app_resilience` (5 passed).
- No native window was opened. Live minimized scale changes, surface loss, and Linux were not exercised. No change intended to matching frames.

## Sources

Original work. Native error classification follows the application policy, not a Chrome web API.
