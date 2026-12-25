# Callbacks run with their document current, 25 December 2026

Owner: the framework track (`crates/divui`). No ABI change.

## What changed

Three kinds of callback now run as `request_animation_frame` and
`ResizeObserver` callbacks already did:

- event listeners (`Element::on`, `on_with`, `on_capture`, the same methods
  of `Document`, and `on:` in `view!`);
- `MediaQueryList::on_change` listeners;
- `task::spawn_local` tasks, on every poll, so also after an `.await`.

In each of them:

- **A document is current**, so `current_document()` and `view!` work. Before,
  both panicked, unless other code had made a document current. A listener has
  the document it is registered with, a task the one that was current when it
  was spawned. The task holds it weakly.
- **Reading a signal subscribes nothing.** Before, a listener that an effect
  caused to run, for example through `Element::focus`, subscribed that effect.
- **No scope is current**, whatever code caused the callback to run. Before, a
  listener that ran while a component was being built saw that component's
  scope, and an effect it created stopped with that component. `use_context`
  therefore always returns `None` there. Its documentation says so and shows
  the pattern: read the value in the component's body and move it in.

The caller's document, effect and scope are restored afterwards, also when the
callback panics. The code is `run_callback` and `unowned` in `context.rs`.

The event's "in passive listener flag" is now cleared by a guard. An error
returned by a C handler already cleared it; a panicking listener did not, and
a later `prevent_default` on that event was ignored.

Two stale doc comments are corrected: `view!` does not wrap `{expression}`
children in a `DynChild`, and a `DynChild` is a `span`, not a
`display: contents` container.

Handlers registered through the C API are called as before.

## Evidence

This is the framework's own contract; Chrome has no counterpart for signals,
scopes or a current document. The passive flag follows the DOM Standard, "To
inner invoke": the flag is set before a passive listener's callback and unset
after it, also when the callback throws.

`crates/divui/tests/callback_context.rs` has 14 tests. With the sources of
`main` in place of this change, 13 fail; the other one,
`an_effect_made_in_a_listener_tracks_its_own_reads`, guards against
suppressing too much.

## Verification

Windows, MSVC:

- `cargo test -p divui --features async,http,testing --test callback_context`:
  14 passed.
- `cargo test -p divui --features async,http,testing`: 523 passed. 10
  are ignored, none of them new: nine documentation examples and one cost
  measurement run by hand.
- `cargo test -p div-components`: 22 passed.
- `cargo test -p div-ffi`: 151 passed.
- `cargo doc -p divui --no-deps --features async,http,testing`: the links in
  the changed comments resolve.

Linux was not run here; CI runs these tests there. No census run is needed:
style, layout, text and paint are untouched.

## Named gaps

- `MenuItem::on_select`, `WindowSpec::on_close_requested` and
  `App::on_platform_event` handlers still run with no document current, so
  `view!` panics in them. They run from the event loop, outside effects and
  scopes. Owner: the framework track (`app_spec.rs`, `window.rs`, `app.rs`).
- `request_animation_frame` and `ResizeObserver` callbacks don't clear the
  current scope. It matters only if a frame is run by hand inside a component
  or a `create_scope`. Owner: the framework track.
- An effect created in a callback belongs to no scope: it runs until its
  document is gone, unless it is created in a `create_scope` that is disposed.
  This is how listeners run from the event loop behaved before.
