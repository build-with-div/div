# RFC 0003: Component primitives

Status: implemented in `crates/div-components/src/primitives`, with the
amendments below. Proposed 10 November 2026. Owner: components track
(Workstream C, unit C2). Consumers: shadcn components (C3). Requests to: the
framework track (`divui`, events and context) and the engine track (A1 data
attributes, A3 top layer). Updated 12 November 2026 for the Div import:
crate names, and the primitives start as a module of `div-components`.
Requests 1, 2, 3 and 7 agreed with the framework track on 12 November 2026,
with the signatures under [Agreed framework API](#agreed-framework-api);
`Children` corrected to borrow its caller (`Children<'a>`) the same day.

## Problem

shadcn/ui builds its interactive components on Radix UI: Radix owns state,
keyboard, focus, ARIA and dismissal, and shadcn adds only classes. Div
has elements, events, focus and signals in its public crate, but no layer of
these behaviors, and a few pieces Radix relies on are missing (see Affected
tracks). The components that need them (tabs, dialog, checkbox and switch in
alpha.1) cannot be built and compared with shadcn in Chromium until both
exist.

## Proposal

This RFC fixes how Radix's behaviors are written for Div. It covers
alpha.1: roving focus, tabs, dismissable layer, focus scope, dialog, checkbox
and switch. Popover, menu, select, tooltip and collapsible follow in alpha.2
on the same pieces.

### Principles

1. **Headless.** A primitive renders elements, sets attributes and handles
   input. It sets no visual style; C3 components style it, today inline and
   later through C1's typed rules.
2. **Radix's DOM contract.** Each part renders the element, `role`, `aria-*`,
   `id` relations, `tabindex` and `data-*` attributes (`data-state`,
   `data-orientation`, `data-disabled`) that Radix renders: `radix-ui` 1.8.1
   as pinned in `tests/fidelity/components/reference/package-lock.json`,
   whose packages are `react-roving-focus` 1.2.1, `react-tabs` 1.2.1,
   `react-dismissable-layer` 1.2.1, `react-focus-scope` 1.3.1,
   `react-dialog` 1.3.1, `react-checkbox` 1.4.1 and `react-switch` 1.4.1.
   shadcn's variants select on these
   (`data-[state=active]:bg-background`), so C1 maps them to RFC
   0001's `Data(...)` conditions unchanged, and the reference pages stay
   comparable element by element.
3. **Radix's behavior, checked in Chromium.** Every keyboard, pointer and
   focus rule is copied from the pinned Radix source, and a trace harness
   (below) compares the result with Radix running in Chromium. Where this RFC
   summarizes a rule, the Radix source is the specification.
4. **Controlled or uncontrolled.** A value is either owned by the primitive
   (a default) or by the caller (a signal and a change callback), as Radix's
   `useControllableState`.
5. **Public crate only.** Primitives use `divui`'s public API. What they
   cannot do with it is listed under Affected tracks, each with the interim
   used until it lands.

### Crate and module layout

A `primitives` module of `div-components`, kept free of styling so it can
later become its own crate (`div-primitives`, working name) that an app can
use without shadcn's look, as with Radix's own packages. That split needs a
row in the ownership table of `AGENTS.md`, in its own PR.

```
crates/div-components/src/primitives/
  mod.rs            re-exports
  controllable.rs   Controllable<T>: default value or Signal<T> + on_change
  id.rs             unique ids for aria-controls / aria-labelledby
  keys.rs           key names from keyboard events (request 2)
  collection.rs     ordered items of a group, in tree order
  roving_focus.rs   RovingFocusGroup, RovingFocusItem
  tabs.rs           Tabs, TabsList, TabsTrigger, TabsContent
  dismissable.rs    DismissableLayer and its layer stack
  focus_scope.rs    FocusScope (trapped, looped, auto focus, restore)
  dialog.rs         Dialog, Trigger, Portal, Overlay, Content, Title,
                    Description, Close
  checkbox.rs       Checkbox, CheckboxIndicator
  switch.rs         Switch, SwitchThumb
```

### Shared pieces

**State.** `Controllable<T>` holds either an internal `Signal<T>` seeded
from a default, or the caller's signal; setting it calls `on_change` in both
cases, and in the controlled case leaves the update to the caller, as Radix
does.

**Parts and context.** Radix passes the root's state to its parts through
React context. Div has no context API yet, so a compound primitive is
created as a handle and each part takes it as a prop:

```rust
let tabs = TabsState::new(TabsOptions { default_value: Some("account"), ..Default::default() });
view! {
    <Tabs state={tabs.clone()}>
        <TabsList state={tabs.clone()}>
            <TabsTrigger state={tabs.clone()} value="account">"Account"</TabsTrigger>
        </TabsList>
        <TabsContent state={tabs.clone()} value="account">...</TabsContent>
    </Tabs>
}
```

With a context API (request 1) the `state` props disappear and the markup
matches Radix's.

**Items in order.** Roving focus moves through a group's items in tree
order, as Radix's `Collection` sorts by DOM position. Items register with
the group on mount and unregister on cleanup; the order is read from the
tree when a key is handled, so reordering needs no bookkeeping.

**Ids.** Parts that refer to each other (`aria-controls`,
`aria-labelledby`) get ids from a per-document counter. The values are
never compared with Chromium's; only the relations are.

**Mounting.** Radix's `Presence` mounts a part while it is open (tab
content, dialog content) and unmounts it after. `Show` does the same.
Exit animations (`data-[state=closed]:animate-out`) need animation events
from typed rules and wait for C1.

### Primitives

**RovingFocusGroup.** One item has `tabindex="0"` and the rest `-1`, so Tab
enters the group once. Arrow keys move focus by orientation and direction
(`ArrowLeft`/`ArrowRight` horizontal, `ArrowUp`/`ArrowDown` vertical,
reversed in `dir="rtl"`), `Home`/`PageUp` and `End`/`PageDown` go to the
ends, `loop` wraps, disabled items are skipped, and a key with Ctrl, Alt,
Meta or Shift is ignored. Focus entering the group moves to the active item.
Shift+Tab from an item leaves the group.

**Tabs.** Root: `value`, `default_value`, `orientation`, `dir`,
`activation_mode` (automatic or manual). List: `role="tablist"`,
`aria-orientation`, a looping roving focus group. Trigger: a `button` with
`role="tab"`, `aria-selected`, `aria-controls`, `data-state`
(`active`/`inactive`) and `data-disabled`; a primary-button `mousedown`
without Ctrl selects it, Enter or Space selects it, and in automatic mode so
does receiving focus. Content: `role="tabpanel"`, `aria-labelledby`,
`tabindex="0"`, `data-state`. An inactive panel stays in the tree with the
`hidden` attribute; Radix's `Presence` unmounts only its children, which
mount again when the tab is selected.

**DismissableLayer.** Escape (for the topmost layer only), a pointer down
outside the layer, and focus moving outside it each call a cancellable
handler, then `on_dismiss`. Layers form a stack in the document; a modal
layer makes the rest of the page ignore the pointer
(`disableOutsidePointerEvents`). Listeners sit on the document root in the
capture phase; "outside" is a parent walk from the event target.

**FocusScope.** When trapped, Tab and Shift+Tab cycle inside the scope.
On mount it focuses the first tabbable element that is not a link, or the
scope itself; on unmount it returns focus to the element focused before. The
engine's modal root (`Document::set_modal_root`) already contains Tab
navigation, focuses the first candidate and restores the previous focus;
the scope uses it and adds Radix's choice of first element. The engine
holds one modal root, so nested dialogs need a stack (request 4).

**Dialog.** Root: `open`, `default_open`, `modal`. Trigger:
`aria-haspopup="dialog"`, `aria-expanded`, `aria-controls`, `data-state`.
Portal: the content and overlay leave the normal tree for the top layer
(A3); until then they are appended at the end of `<body>` with
`position: fixed`. Overlay: `data-state`. Content: `role="dialog"`,
`aria-labelledby` (Title), `aria-describedby` (Description), `data-state`, a
trapped focus scope and a dismissable layer when modal; scrolling of the
page is locked while open (`overflow: hidden` on `<body>`), and everything
outside is hidden from assistive technology. Closing returns focus to the
trigger. Close: a button that closes.

**Checkbox and switch.** A `button` with `role="checkbox"` (or `"switch"`),
`aria-checked` (`true`, `false`, or `mixed` for an indeterminate checkbox)
and `data-state` (`checked`, `unchecked`, `indeterminate`). A click toggles
it; for a checkbox, Enter is ignored, as in Radix. The indicator and the
thumb carry the same `data-state`. Radix's hidden form input is out of scope
until forms (B2).

## Affected tracks

The components track builds the primitives (C2) and the shadcn components on
them (C3); C1 maps their `data-*` attributes to typed-rule conditions. The
framework and engine tracks are asked for the following. Each owning track
designs its API; the names here only state the need. Until a request lands,
the primitives use the interim shown.

| # | Need | Track | Interim |
| --- | --- | --- | --- |
| 1 | A context API: `provide_context` / `use_context` scoped to the reactive owner, so parts find their root | framework | the state handle as a prop |
| 2 | Key names on keyboard events (`Key::ArrowRight`, `Home`, `End`, `PageUp`, `PageDown`, `Escape`, `Enter`, `Space`, `Tab`) and `repeat`, as the DOM's `KeyboardEvent.key`; today a listener sees `key_code` and `key_text` | framework (events) | a table from `key_code`, tested on Linux and Windows |
| 3 | `view!` to fill omitted optional props, so `<TabsTrigger value="a">` needs no `disabled=false`. `#[component]` already accepts `#[prop(optional)]` (the props field becomes `Option<T>`), but `view!` builds the props as a struct literal of the attributes given, so an omitted prop is a missing field and a given one must be written `Some(..)` | framework (`div-macros`) | every prop passed |
| 4 | A modal root stack (push and pop) for nested dialogs | engine | one modal dialog at a time |
| 5 | The top layer, with `inert` outside a modal (A3) | engine | the modal root and `position: fixed` at the end of `<body>` |
| 6 | Restyle on attribute change (A1), so `data-state` drives shadcn's variants | engine | components set inline styles from the state signals |
| 7 | `Element::contains(&Element)` | framework | a parent walk |
| 8 | The user-agent rule `[hidden] { display: none }` | engine (style) | an inactive panel also gets an inline `display: none` |

Already present and used as is: `tabindex` in sequential focus order
(negative values leave it), `focus`/`blur`, `focusin`/`focusout` with the
related element, `Document::focused_element`, `Document::advance_focus`,
`Document::set_modal_root`, capture-phase listeners (`Element::on_capture`)
and `Show`.

### Agreed framework API

The framework track designed requests 1, 2, 3 and 7 against `main` at
`ad4da5d`, and the components track agreed on 12 November 2026. They land
in this order, one PR each: 7, 2, 3, 1.

**7. `Element::contains`.** Inclusive, as the DOM's `Node.contains`; false
for elements of different documents; `StaleHandle` if either is gone, as
`is_same_node`. A walk up `other`'s parents.

```rust
impl Element {
    pub fn contains(&self, other: &Element) -> Result<bool, Error>;
}
```

**2. Key names and `repeat`.** One always-compiled `divui::Key`
(`divui::menu::Key` and `divui::testing::Key` become aliases of it).
`Event::key()` reads the key code first, so native and headless input give
the same names; it is `None` for other events and unnamed keys.

```rust
#[non_exhaustive]
pub enum Key {
    Char(char), Enter, Escape, Tab, Space, Backspace, Delete,
    Home, End, PageUp, PageDown, ArrowUp, ArrowDown, ArrowLeft, ArrowRight,
    Function(u8),
}
impl Event {
    pub fn key(&self) -> Option<Key>; // keydown and keyup
}
// new field `pub repeat: bool` on Event: true for a platform-repeated keydown
impl Document {
    pub fn dispatch_key(&self, event_type: KeyEventType, key: Key,
                        modifiers: Modifiers, repeat: bool) -> Result<(), Error>;
}
```

`dispatch_key_input` and `dispatch_key_event` keep their signatures and
send `repeat: false`. Modifiers stay `event.modifiers`.

**3. Optional props.** `#[component]` generates a props builder and `view!`
calls it, so an omitted `#[prop(optional)]` prop takes `Default::default()`,
a new `#[prop(default = expr)]` takes the expression, a given prop is its
plain value (not `Some(..)`), and a missing required prop is still a
compile error. Radix's `loop` is a Rust keyword; the primitives call it
`looping` (`#[prop(default = true)] looping: bool`).

**1. Context.** Re-exported from `divui` and the prelude:

```rust
pub fn provide_context<T: Clone + 'static>(value: T);
pub fn use_context<T: Clone + 'static>() -> Option<T>;
pub fn expect_context<T: Clone + 'static>() -> T;

/// A component's children, built when the component calls `build()`.
pub struct Children<'a>(Box<dyn FnOnce() -> Vec<ViewNode> + 'a>);
impl<'a> Children<'a> {
    pub fn new(build: impl FnOnce() -> Vec<ViewNode> + 'a) -> Self;
    pub fn build(self) -> Vec<ViewNode>;
}
impl IntoView for Children<'_> { /* builds the children */ }
impl Default for Children<'_> { /* no children */ }
```

`view!` passes children as a closure that borrows rather than moves, so
locals used inside the children stay usable after the `view!` without a
clone. A part that provides context (the root: `Tabs`, `Dialog`) writes
`children: Children`, `#[component]` adds the lifetime, and it calls
`build()` after `provide_context`; `children: Vec<ViewNode>` stays eager.
Because the closure borrows the caller, a component builds its children
before it returns; it cannot keep them to build later. A `ChildrenFn` that
can be stored and built again (for content `Show` creates later) would be a
separate addition if a component needs it. Each
component runs in its own child scope, and an effect re-runs in the scope
that created it, so content built later by `Show`, `For` or `DynChild`
finds its context. Context is read in a component's body or an effect, not
in a listener or after an `.await`: the primitives clone what they need
into their listeners.

## Migration

1. This RFC merges first. It changes no code.
2. The components track adds the `primitives` module to `div-components`,
   one PR per group: roving focus and tabs; checkbox and switch; dismissable
   layer, focus scope and dialog. Each uses the interims above and brings
   its trace fixtures. `div-components` uses the public `divui` crate only,
   so `main` stays green between these PRs.
3. As each request lands in its owning track, a components PR replaces the
   interim. Its trace and pixel results must not get worse.

## Verification

**Behavior traces.** Each interactive fixture gets a script of steps:
a key press, a click at an element's center, or a focus change. The harness
runs it twice:

- on the shadcn reference page in pinned Chromium, through CDP
  (`Input.dispatchKeyEvent`, `Input.dispatchMouseEvent`);
- on the Div fixture, through the public `Document` dispatch API in a
  headless app.

After each step it records the focused element and, for every element in
the fixture, its `role`, `aria-*`, `data-*`, `tabindex` and whether it is
mounted. Elements are named by `data-slot` and position, so ids do not
matter. The two traces must be equal step by step; the first difference is
reported with both states.

The first scripts:

- tabs: Tab into the list, arrows in both directions with wrapping, Home
  and End, a disabled trigger skipped, automatic and manual activation, and
  a click;
- dialog: open with the trigger, focus inside, Tab and Shift+Tab cycling,
  Escape closing and focus back on the trigger, a click on the overlay;
- checkbox and switch: a click and Space.

**Pixels.** Every state a script reaches that shadcn can render statically
(the second tab active, the dialog open, a checked checkbox) is also a
reference page, compared pixel by pixel like the static components.

**Unit tests.** Controllable state, the item order, the key table and the
layer stack are tested in the crate.

## Out of scope for alpha.1

Popover, dropdown menu, select, tooltip, collapsible and a general portal
(alpha.2, with anchor positioning from A3); typeahead; exit animations;
Radix's hidden form inputs; and touch-specific behavior.

## Amendment, 10 December 2026: the dialog as built

The dialog differs from the plan above in three ways:

- **Own code on the native `<dialog>`.** RFC 0015 gave Div a top layer,
  inertness and the dialog focusing steps, so the primitive uses
  `showModal()` instead of a focus scope, a dismissable layer and a portal.
  It is written from the WAI-ARIA APG's "Dialog (Modal)" pattern and the
  HTML Standard's dialog element (4.11.4), not ported from Radix; the
  ledger lists no Radix source for it. The trace harness is still
  meant to compare it with Radix's `Dialog` black-box. That needs Radix's
  Dialog in the harness bundle, which means installing the pinned npm
  packages, and that install waits on the user's approval.
- **Parts.** `DialogState::trigger`, `content`, `title`, `description` and
  `close_button`. There is no separate portal (the top layer is the
  portal) and no overlay element (`::backdrop`, RFC 0015 PR 4).
  `role="dialog"` is the `<dialog>` element's implicit role.
- **Not yet.** A non-modal dialog (`modal: false`), locking the page's
  scroll while open, and nested-dialog behaviour beyond what the top layer
  gives. Radix does all three; the black-box trace will show what
  difference remains.

The verification scripts above stand. Until the trace runs, the crate's
unit tests cover opening with the trigger, focus inside, Tab and Shift+Tab
wrapping, Escape and the close button returning focus to the trigger, and
a press on the backdrop.

## Amendment proposed by the components track, 11 December 2026: parts find their root through context

Status: proposed by the components track; reviewed by the framework track,
which owns this RFC. It changes no code. The code follows once both
framework PRs it needs are on `main`:

- **PR A:** `provide_context`, `use_context` and `expect_context` (request 1).
- **PR B:** `Children`, built when the component calls `build()`. Until
  children are built lazily, a root's parts are built before the root's body
  runs, so they cannot see what it provides. PR B also adds two things this
  amendment relies on, both approved by the orchestrator:
  - `#[prop(into)]`, opt-in per prop: the setter takes `impl Into<T>`;
  - `From<Vec<ViewNode>> for Children<'_>`, with a children setter that
    takes `impl Into<Children>`.

This amendment replaces interim 1 (the state handle as a prop) for tabs and
the dialog. Checkbox and switch have no parts that need it.

**How a part finds its root.** Each component body runs in its own child
scope, and `use_context` and `expect_context` walk from the current scope
up to the root scope, so the nearest provider wins. A root calls
`provide_context` and then `children.build()` in its body, so its parts'
scopes are children of the root's. A part's eager `Vec<ViewNode>` children
are built inside that `build()`, so they are in the root's scope too. An
inner `Tabs` provides in its own scope and builds its own children there,
so its parts find it, and parts after the inner `Tabs` still find the outer
one.

**Tabs.** The root keeps its `state` prop: the caller creates the
`TabsState`, as now, and keeps it to read or set the selection. The root
calls `provide_context(state.clone())`, then `children.build()`, so its
`children` prop becomes `Children`. `TabsList`, `TabsTrigger` and
`TabsContent` keep `state` as `#[prop(optional, into)] state:
Option<TabsState>`. A part uses the given state, else the context's, so an
explicit `state` wins over a nearer provider. The explicit `state` stays on
every part as an override, and as the path that cannot panic. Without it, a
part reads the context with a message that names the part and its root,
rather than `expect_context`, whose message names only the type:

```rust
let state = state.unwrap_or_else(|| {
    use_context::<TabsState>()
        .unwrap_or_else(|| panic!("TabsTrigger must be inside a Tabs, or be given state"))
});
```

Each part's documentation says it must be inside a `Tabs` unless it is
given `state`. Markup can then match Radix's except on the root:

```rust
let tabs = TabsState::new(TabsOptions { default_value: Some("account".into()), ..Default::default() });
view! {
    <Tabs state={tabs}>
        <TabsList>
            <TabsTrigger value="account">"Account"</TabsTrigger>
        </TabsList>
        <TabsContent value="account">...</TabsContent>
    </Tabs>
}
```

`TabsContent` mounts its children once and detaches them while its tab is
inactive, as now, so `Children` (built once) is enough and no `ChildrenFn`
is needed.

**Dialog.** `DialogState` and its part methods (`trigger`, `content`,
`title`, `description`, `close_button`) stay as they are. New headless
components in `primitives::dialog` wrap them, in the same pattern:

- `Dialog { state, children: Children }` provides the state and returns its
  children as a fragment; like Radix's root, it renders no element.
- `DialogTrigger`, `DialogContent`, `DialogTitle`, `DialogDescription` and
  `DialogClose` take `state` as the tabs parts do: given, else from context,
  with the same kind of message (for example, "DialogTitle must be inside
  a Dialog, or be given state").

The `<dialog>` stays mounted while closed, so `Children` (built once) is
enough here too.

**The title and description order.** `DialogState::content()` sets
`aria-labelledby` and `aria-describedby` only if the title and description
already exist when it runs. In today's markup they are built before
the content, as eager children. With `Children`, `DialogContent`'s body
runs first. So `DialogContent` calls `children.build()` before
`state.content()`, then appends the built children to the content. The
alternative is to make the two attributes follow the title and description
reactively.

The shadcn-styled dialog (C3) is built on these components when its source
is vendored.

**Source compatibility.** Existing markup, with `state={..}` on every part,
keeps compiling and behaving the same, so callers can move part by part.
`#[prop(into)]` makes `state={tabs.clone()}` a `Some(tabs)` through
`From<T> for Option<T>`.

| Change | Break? | Migration |
| --- | --- | --- |
| `Tabs`'s `children` prop: `Vec<ViewNode>` to `Children` | `view!` callers: unchanged. Explicit `children={vec}`: unchanged, because PR B converts a `Vec<ViewNode>`. Code that names the props type breaks, because it gains a lifetime (`TabsProps<'a>`): a type annotation, a function taking or returning it, a struct literal, or a direct call `Tabs(TabsProps { .. })`. None exist in this repository. | Name `TabsProps<'_>`; in a struct literal, pass `children: vec.into()` or `Children::new(\|\| vec![..])`. |
| The parts' `state` prop becomes optional | No: `#[prop(into)]` accepts the plain value | None; deleting the attribute is optional. |
| A part with no `state`, outside its root | A new runtime panic naming the part and its root ("TabsTrigger must be inside a Tabs, or be given state"), where it was a compile error | Put the part inside its root, or give it `state`. |
| Dialog components | No: additions | None. |

**Verification.** These stay unchanged and must stay green:

- the tabs and dialog tests in `div-components`;
- the fixtures in `tests/fidelity/components/render`, which keep their
  `state={..}` markup while it is accepted;
- the recorded Radix traces (`traces-v1.json`) and the pixel evidence.

New tests:

- markup without part `state` props builds the same DOM (attributes, ids
  and relations) and the same behaviour as markup with them;
- nested tabs each find their own root;
- a part given `state` uses it over a nearer provider;
- a part outside its root, without `state`, panics with its message (one
  test per tabs and dialog part);
- a dialog built with the new components has `aria-labelledby` and
  `aria-describedby`, as the method-built dialog does, and passes the
  dialog primitive's existing scenarios.

Context is read only in component bodies; the listeners keep the clones
they take there, as RFC 0003 already says.

## Amendment, 25 December 2026: reactive ownership and re-entrancy

The primitives are built on signals, memos, effects and scopes. This amendment
fixes the rules those follow. It replaces "an effect re-runs in the scope that
created it" in "Agreed framework API": a re-run now has a scope of its own
inside that one, so it still finds the same context.

**Ownership.**

- A signal, memo, effect, cleanup, context value or nested scope belongs to the
  scope that was current when it was created, and is freed with it. A component
  has its own scope. What is created with no current scope (in `main`, in a
  listener, in an async task or in a cleanup) lives as long as the thread.
- Each run of an effect has its own scope, disposed before the next run. So what
  a run creates ends there, and an `on_cleanup` in an effect runs before every
  re-run. `Show` and `For` keep their content between runs of their own
  effect and dispose it when the condition or the list says so.
- Each run of a memo has its own scope too, and it lives as long as the value the
  run computed, because that value may hold signals created with it. It is
  disposed when a different value replaces that one. A run whose result is equal,
  or that panics, stores nothing, so its scope is disposed at once.
- Disposal stops all effects of the scope and the scopes in it, then runs the
  cleanups (nested scopes first, each in the order they were registered), then
  stops the memos and drops the values. A cleanup can therefore read and write
  the scope's signals. Cleanups, and the `Drop` of whatever the runtime drops,
  run with no current scope and no current effect: the effect that causes a drop
  does not depend on what that reads.
- An effect may dispose its own scope while it runs. The run goes on to its end;
  what it creates after that is freed when it ends.

**A handle that outlives its scope.** `Signal` and `Memo` are `Copy`, so this
cannot be a compile error.

| Operation | When the scope is gone |
| --- | --- |
| `get`, `with`, `get_untracked`, `with_untracked`, `update` | panics, naming the line that created the signal |
| `try_get` | `None` |
| `Resource::get`, `Resource::loading` | panic, naming the line that created the resource |
| `set`, `SignalSender::send`, `Resource::refetch` | does nothing, because a task may outlive its component |
| `dispose_scope` | does nothing; an id is never reused |

State that several components or windows share belongs in the scope that outlives
them all, or in `main`.

**Order.**

- A write outside any effect runs the effects it triggers before it returns. A
  write inside an effect, a memo, a cleanup, `batch`, or the closure of `update`
  or `with` queues them until that is over. Effects never run inside each other, except that a new
  effect makes its first run at once.
- Triggered effects run in the order they were created. One that is triggered
  again after its turn runs again after the others. An effect that is out of
  date runs before the effects created inside it, which it may be about to end.
- An effect runs once for one change. A memo it reads is up to date; a memo
  computes once for one change, and its readers run only if its value differs.
  Inside `batch` a memo is computed when it is read.
- An effect that is still triggered after 100 runs for one change is stopped and
  reported to `Document::on_error` (standard error without a document or a
  handler), naming the line that created it. It runs again when something it
  read changes later. A memo is stopped after 100 runs with no queued effect
  running in between, because each effect may rightly make it compute again. So
  the size of the app does not matter, with one exception: a memo that creates
  the effects which trigger it is stopped after 100 runs for each live effect.

**User code.** The runtime is never borrowed while it runs effects, memos,
cleanups, `update` closures, or the `Clone`, `PartialEq` and `Drop` of values and
captured data, so all of them may use it. Two uses have no meaning and panic with
a message naming the signal: using a signal inside its own `update` closure
(or updating it inside its own `with` closure), and a memo that reads itself.
An effect that a `with` closure triggers may update that signal, because it runs
after the closure.

**Panics.** The current scope, the current effect and the batch are restored. The
writes made before the panic still trigger their effects, the other queued
effects and cleanups still run, and then the first panic continues to the
caller. A scope or an effect whose first run panics is removed. A memo that
panics has no value. It is not computed again until a dependency changes: its
first reader meets the panic itself, and later ones panic with a message naming
the memo. Every change after which it fails again runs its readers again. If no
reader meets the panic, it goes to whoever made the change.

**New API.** `with`, `with_untracked`, `get_untracked` and `try_get` on `Signal`
and `Memo`, and `untrack(f)`.

**Migration.**

| Change | Breaks existing code? | Migration |
| --- | --- | --- |
| Signals and memos end with their scope | Yes, where a handle leaves the component, row or effect run that created it | Create it in a scope that lives as long as its readers |
| A scope or effect created in an effect ends before the next run | Yes, where it was meant to outlive the run | Create it outside the effect |
| A write in an effect queues its effects | Yes, where the rest of the effect relied on them having run | Read a memo, or move the rest into an effect |

**Verification.** `crates/divui/tests/reactive_reentrancy.rs` and
`crates/divui/tests/reactive_ownership.rs`; the second counts live signals,
effects and scopes over thousands of mounts.
