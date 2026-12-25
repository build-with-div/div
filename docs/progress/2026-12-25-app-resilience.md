# Callback recovery — 25 December 2026

- Native apps contain callback panics under Rust's unwind strategy. Headless documents propagate unless opted in. DOM dispatch reports exceptions and continues per DOM Standard §2.9, “inner invoke”.
- `ErrorBoundary` replaces a failed component, effect or DOM listener's region and provides a fresh retry. A document can set its own root/region fallback. Tasks, frame callbacks and out-of-boundary listeners and effects report without replacing content.
- Listener storage indexes registrations by node; keyed lists move only the rows out of order and retain ownership of work across an unwind.
- Windows: `div.py cargo resilience test -p divui --features async,windows --test app_resilience`: 4 passed, headless. No real window, Linux or full suite run.
- Follow-up: native return-error and surface-size recovery; deeper render stacks; asset failure/lifecycle soak. Rust's panic hook still runs before recovery. Consider simplifying keyed row reconciliation and effect panic plumbing.

## Sources

Original work.
