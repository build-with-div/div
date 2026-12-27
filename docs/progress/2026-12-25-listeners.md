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

A scope cleanup or a `Signal::update` closure can cause an event too, for
example when a closing dialog gives the focus back. Both run while the runtime
is borrowed, so its effect and scope can't be set aside. The listener then runs
with its document current and nothing else changed; no signal can be read there
in any case (see the gaps).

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

`crates/divui/tests/callback_context.rs` has 18 tests. Three run a focus
listener from a scope cleanup, from a `Show` that closes and from a
`Signal::update` closure; they fail if `unowned` insists on borrowing the
runtime. One checks that a view built in a listener, in a scope that is
disposed, doesn't keep its document alive. Of the other 14, 13 fail with the
sources of `main` in place of this change; the last,
`an_effect_made_in_a_listener_tracks_its_own_reads`, guards against
suppressing too much.

## Verification

Windows, MSVC:

- `cargo test -p divui --features async,http,testing --test callback_context`:
  18 passed.
- The same command for the 12 other targets on listeners, effects, scopes,
  focus, dialogs, media queries, resize observers, tasks and view children: 71
  passed.
- `cargo test -p div-components --lib primitives`: 17 passed.
- `cargo test -p div-ffi`: 151 passed.
- The whole suites ran before the last commit, which makes `unowned` accept a
  borrowed runtime, and were not repeated after it:
  `cargo test -p divui --features async,http,testing` with 523 passed and 10
  ignored, none of them new (nine documentation examples and one cost
  measurement run by hand), and `cargo test -p div-components` with 22 passed.
- `cargo doc -p divui --no-deps --features async,http,testing`: the links in
  the changed comments resolve.

After a rebase on `main` at eede50c, `callback_context` (18) and 17 other
`divui` targets passed again on Windows, 110 tests in all, and
`callback_context` also passed on Linux. Nothing else was run on Linux; CI runs
these tests there. No census run is needed: style, layout, text and paint are
untouched.

## Named gaps

- `MenuItem::on_select`, `WindowSpec::on_close_requested` and
  `App::on_platform_event` handlers still run with no document current, so
  `view!` panics in them. They run from the event loop, outside effects and
  scopes. Owner: the framework track (`app_spec.rs`, `window.rs`, `app.rs`).
- `request_animation_frame` and `ResizeObserver` callbacks and
  `Document::on_error` handlers don't clear the current scope. It matters only
  if a frame is run by hand inside a component or a `create_scope`. Owner: the
  framework track.
- An effect created in a callback belongs to no scope: it runs until its
  document is gone, unless it is created in a `create_scope` that is disposed.
  This is how listeners run from the event loop behaved before.
- A view with dynamic text (`{signal.get()}`) built in a callback outside a
  `create_scope` keeps its document in memory for the rest of the program. With
  no current scope, `on_cleanup` never frees its closure, and the text's
  closure holds the text node, which holds the document. The cause is older,
  but `view!` in a listener now makes it easy to reach. Until it is fixed,
  build such a view in a `create_scope` and dispose that; the documentation of
  `Element::on` says so. Owner: the framework track (`scope.rs`,
  `view_child.rs`).
- A listener that a scope cleanup or a `Signal::update` closure causes to run
  still panics if it uses a signal or creates an effect, as before, because
  the runtime is borrowed. Owner: the framework track (`runtime.rs`,
  `signal.rs`).
