# RFC 0015: The top layer and `<dialog>`

**Status:** Accepted by the user on 21 November 2026, with Tab wrapping
inside a modal dialog (see Proposal 2, Focus). It adds public API and
changes what `set_modal_root` does. Implementation follows the Migration
order below.

**Owner:** the components track, taking platform-plan item H4
([`platform-plan.md`](../platform-plan.md), section 1, "HTML elements").
The engine lane reviews the engine changes, and the framework lane
reviews the `divui` API.

**Consumers:**
- the components track (shadcn's `Dialog`; later `AlertDialog`, `Sheet`
  and `Drawer`);
- the interactions and Git samples (Radix `Dialog`, cmdk);
- later, H5 (`popover`), H6 (anchor positioning) and H7 (`inert`), which
  build on the same top layer and inertness.

## Problem

Radix, cmdk and shadcn open modals with `showModal()` or emulate it. Div
has none of what a modal needs:

- **No element or top layer.** There is no `dialog` element:
  `tag_definition` in `crates/divui/src/element.rs` rejects the tag. Div
  has no top layer and no `::backdrop`. `:modal` parses but fails to match
  as `unsupported` (`crates/div-engine/src/selector_match.rs`).
- **A focus-only modal root.** The only modal mechanism is
  `Document::set_modal_root` (`crates/div-engine/src/interaction.rs`). It
  confines focus, Tab and the accessibility `modal` flag to one subtree.
  It does not block pointer input outside the subtree and does not change
  stacking. Escape does not close it. It restores focus unconditionally.
  So a ported modal needs a hand-made portal, a full-screen overlay and
  its own key handling, each of which differs from Chromium.
- **WPT.** `html/semantics/interactive-elements/the-dialog-element` at the
  WPT pin `09d377d9` has 180 files, among them 33 reftests. Div cannot run
  any of them.

## Proposal

The behavior is Chromium 147.0.7727.50's (BSD
`third_party/blink/renderer/core/html/html_dialog_element.cc`), and the
HTML and CSS Position 4 specifications where Blink follows them. Blink
features that 147 ships only as experimental are left out:
- `DialogNewFocusBehavior`: 147 runs the legacy dialog focusing steps;
- `DialogCloseWhenOpenRemoved`: removing `open` does not close a dialog.

What the source leaves open was measured with real input in pinned
Chromium (`dialog-v1`, Migration PR 1: 23 scenarios and 15 geometry
records, captured twice and identical). "Measured" below refers to it.

**1. The element.** `dialog` becomes an element (`ElementTag::Dialog`) with
the HTML rendering section's UA rules:
- `dialog { position: absolute; inset-inline: 0; width: fit-content;
  height: fit-content; margin: auto; border: solid; padding: 1em;
  background: Canvas; color: CanvasText }`;
- `dialog:not([open]) { display: none }`;
- `dialog:modal { position: fixed; overflow: auto; inset-block: 0;
  max-width: calc(100% - 6px - 2em); max-height: calc(100% - 6px - 2em) }`;
- `::backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.1) }`.

These are taken from the specification, not from Blink's `html.css`,
which is LGPL. They go into the fidelity lane's UA stylesheet (RFC 0004).
If that sheet has not landed yet, they go in a small engine sheet of
origin `CascadeOrigin::UserAgent`, which the fidelity lane absorbs later.

**2. The `divui` API**, on `Element`. Each method returns
`Err(Error::InvalidArgument("not a dialog"))` on other elements.

```rust
impl Element {
    pub fn show_modal(&self) -> Result<(), Error>;
    pub fn show(&self) -> Result<(), Error>;
    pub fn close(&self, return_value: Option<&str>) -> Result<(), Error>;
    pub fn request_close(&self, return_value: Option<&str>) -> Result<(), Error>;
    pub fn return_value(&self) -> Result<String, Error>;
    pub fn set_return_value(&self, value: &str) -> Result<(), Error>;
}

// The shadcn pattern: open from a trigger, close from inside.
trigger.on("click", move |_| dialog.show_modal().unwrap())?;
close.on("click", move |_| dialog.close(None).unwrap())?;
```

**Errors.** Blink's `InvalidStateError` cases return a new
`Error::InvalidState(&'static str)` with Blink's message:
- `show()` on a modal dialog;
- `show_modal()` on a non-modal dialog that is open;
- `show_modal()` on a dialog that is not in the document.

A call that finds the dialog already open in the same mode does nothing.

**Events**, with Blink's targets and timing:
- `beforetoggle`: cancelable when opening; cancelling it stops the open.
- `toggle`: a task, coalesced as Blink coalesces it.
- `cancel`: cancelable as the close-watcher rules allow. A second Escape
  without user activation in between cannot be cancelled.
- `close`: queued and fired with the next animation frame's events.

Div has no toggle events yet. The two toggle events carry `old_state` and
`new_state` (`"open"` or `"closed"`) on the event, as `ToggleEvent` does.

**Focus.**
- On open, the legacy focusing steps run. They focus the first autofocus
  focusable descendant, else the first focusable descendant, else the dialog
  itself; nested dialogs are skipped. If nothing can be focused, focus is
  cleared. A dialog element is click-focusable, so a dialog with nothing
  focusable inside takes focus itself (measured).
- `close` restores focus to the element focused before the dialog opened,
  without scrolling. For a non-modal dialog it does so only if focus is
  inside the dialog.
- **Tab at the edges (decided by the user on 21 November 2026).** In
  Chromium, Tab from the last focusable element of a modal dialog, or
  Shift+Tab from the first, moves focus out of the document to the
  browser's own UI (measured: the page loses focus). A Div window has no
  browser UI, so Tab wraps to the start of the dialog and Shift+Tab to its
  end, as `modal_root` does today. The user chose this over leaving focus
  nowhere until the next Tab. This is the one place where Div departs from
  the measured behavior, and the replay test records it as a deliberate
  difference.

**3. The top layer** (engine).
- **The list.** The document keeps an ordered top layer. `show_modal`
  appends the dialog, and `close` or removing the dialog from the document
  takes it out. `show` puts nothing in the top layer.
- **Layout.** A top-layer element and its `::backdrop` generate boxes whose
  containing block is the initial containing block. A computed `position`
  of `static` or `relative` is used as `absolute` (CSS Position 4, "top
  layer").
- **Paint and hit testing.** Top-layer elements paint after the document in
  top-layer order, each above its own `::backdrop`. Their ancestors' clip,
  opacity, transform and overflow do not apply. Hit testing runs in the
  reverse order, and a hit on a `::backdrop` targets its dialog (Blink's
  `FindNearestDialog`).
- **Matching.** `:modal` and `:open` match.

**4. Inertness.**
- While a modal dialog is open, everything outside the topmost modal
  dialog is inert:
  - it cannot be focused and is not in the Tab order;
  - it is not in the accessibility tree;
  - it receives no pointer events.
- A press on inert content, or on the backdrop, is delivered to the topmost
  modal dialog (`mousedown`, `mouseup` and `click` target it) and focuses
  the dialog itself. A press on non-focusable content inside the dialog
  also focuses the dialog. Tab from the focused dialog goes to its first
  focusable element. (All measured.)
- Removing `open` from a modal dialog, without `close()`, hides it but
  leaves it `:modal` and the rest of the document inert. Focus is cleared,
  and presses reach the root, until the dialog is shown again (measured;
  Chromium 147's behavior, which Div copies).
- `set_modal_root` changes, and is deprecated: it now makes everything
  outside its root inert in the same way, but without the top layer or a
  backdrop. Its unconditional focus restore stays, so its callers keep
  working until they move to `show_modal`.

**5. Escape.** An Escape `keydown` that no listener cancels is a close
request for the topmost open modal dialog. It dispatches `cancel` and,
unless that is cancelled, calls `close` with no return value.
- A non-modal dialog ignores Escape, as Blink's default `closedby` (Auto,
  which means `none` when non-modal) does.
- `closedby` and light dismiss are left to H5.

**Out of scope:**
- moved to H5: `popover`, `closedby` and light dismiss. H5 also owns a
  popover in the top layer: the `html_dialog` coverage area's
  `dialog-popover-overlay` (`<dialog open popover>` over a
  `contain: layout` box) needs it and is a named gap until H5 lands;
- moved to H7: the `inert` attribute;
- not covered: `method="dialog"` form submission, iframes and `<object>`,
  close-watcher sources other than Escape, transitions of `overlay`, and
  the C ABI.

## Affected tracks

- **Engine.** Owns the code in `div-dom` (the tag), `div-engine` (the top
  layer, inertness, `:modal`, `:open` and `::backdrop`), `div-layout` (the
  top-layer containing block) and `div-paint` (the top-layer pass).
  - The changes stay within top-layer and dialog code.
  - The top-layer paint pass is based on the SVG lane's partial redraw
    (A1), which goes first in `painter.rs`.
  - The pseudo-class work follows #107 (selector state invalidation).
  - The WPT porter's static IR (`tools/wpt/javascript_mutation_ir.mjs`)
    learns `showModal()`, `show()` and `close()` as mutations; `remove()`
    is already one. The engine reviews it, and the renderer contract's
    pinned mutation audit is regenerated, or its change explained, in that
    PR. The framework's T3 (RFC 0005) is a separate module,
    `tools/wpt_script/`, so the two do not conflict.
- **Framework.** Owns `divui`: the tag line, the API above,
  `Error::InvalidState`, the Escape default action, and the event types.
  - Adding the error variant breaks exhaustive matches on `divui::Error`.
  - `set_modal_root`'s doc comment records its deprecation.
- **Fidelity.** Its UA sheet receives the four rules in Proposal 1.
- **Components and samples.** Move from `set_modal_root` and hand-made
  overlays to `show_modal`. Focus-preserving chrome cancels `mousedown`
  (RFC 0007 §8).

## Migration

One PR at a time. Each keeps `main` green and records its results in
`docs/progress/tracks/components.md`.

PR 3 was split on 22 November 2026 so that the engine work could land
while the SVG lane's A1 changes `painter.rs`; the paint pass moved to 3b.
The UA element rules and the `divui` tag moved from PR 4 to 3a, and the
oracle's gates became field level. `remove_open_attribute` waited for a
focus fixup (Chromium clears focus when the focused element stops being
rendered); since 24 November 2026 `divui` runs it at the end of each frame,
measured by `focus-fixup-v1`, and the engine replays the scenario. The modal
`max-width`/`max-height` wait for engine 0.2 PR 2 (`calc()` in `width`,
`height`, `min-*` and `max-*`, with `em` and `%`).

On 27 November 2026 the porter work 3b's reftests need moved into a PR of
its own, 3p, which lands before 3b. The porter creates a dialog as the
engine's named element and lets the engine's UA rules, `:modal` and top
layer style and place it. It adds, through `set_property`, only what the
author's CSS declares (the engine's decision on the style channel), and
the final open, closed or modal state. The reftests are measured in a
coverage area of their own, `tools/coverage/html_dialog`, whose scripts
are lowered with the renderer contract's Acorn frontend and validators.
The area is the whole `the-dialog-element` directory, by a stated rule
rather than a chosen list: every test document is ported or reported with
the porter's reason, and every other file is reported as excluded with
its reason. 3b's gate is then the top-layer reftests passing against its
renderer.

3a's sheet is not the specification's rules verbatim. Until their owners
close them, these gaps remain:

| Gap | Effect | Owner |
| --- | --- | --- |
| Logical insets: `left`, `right`, `top` and `bottom` stand for `inset-inline` and `inset-block` | A non-modal dialog in a vertical writing mode gets the wrong axis | Engine, platform-plan item S7 |
| System colors: white and black stand for `Canvas` and `CanvasText` | A dialog under a dark `color-scheme` property keeps its light colors. With `prefers-color-scheme: dark` and no such property, pinned Chromium keeps them too, so `Document::set_color_scheme` alone must not change them | Engine, with item S7's `color-scheme` property, the only thing that closes this gap |
| The modal `max-width` and `max-height`, `calc(100% - 6px - 2em)`, are left out | A modal dialog larger than the viewport is not clamped | Engine 0.2 PR 2: `calc()` in `width`, `height`, `min-*` and `max-*`, with `em` and `%` |

| # | PR | Gate |
| --- | --- | --- |
| 1 | **Chromium dialog oracle** (no product code). Captured twice from real input at 1x, with a replay test that lists every scenario as pending. | Byte-stable capture; the replay test passes with its pending list |
| 2 | **WPT porter mutations** (`showModal`, `show`, `close`), reviewed by the engine. | The porter's own tests; `generate_renderer_contract.py --check` |
| 3a | **Engine top layer, without paint:** the tag (S6a's local name, and `dialog` in `divui`'s tag table, reviewed by the framework), the top-layer list, inertness (the `set_modal_root` change), `:modal`, `:open`, hit testing, the focusing steps, and the three UA element rules (`dialog`, `dialog:not([open])`, `dialog:modal`) adapted from the specification text, with the three named gaps below; the porter rejects `show()`/`close()` on receivers that are not elements. | The oracle replayed by the engine, field by field: ten no-paint click and focus scenarios (input events, focus and each dialog's `open`, `:modal` and `returnValue` exact) and all 15 geometry records (box, client and scroll sizes, computed style). Pending fields name their owner, and a pending field that matches fails the test: the toggle-family events (PR 5); `max-width`/`max-height` and the boxes they limit (engine 0.2 PR 2: `calc()` in `width`, `height`, `min-*` and `max-*`, with `em` and `%`) |
| 3p | **The porter's `<dialog>` and top layer**, opted into by a coverage area (`area.json`), reviewed by the engine (porter, fixture codegen and IR) and by fidelity and setup (CI's sparse checkout, the capture's data commit). The census porter keeps rejecting `<dialog>` and `showModal()`. | The porter's tests, among them the engine's three style-channel cases; `port_coverage_area.py --check` for `html_dialog`, and `css_grid` byte for byte; `generate_renderer_contract.py --check`; the ported pages of the `html_dialog` area captured in the pinned Chromium at all four profiles. Cases that fail on `main`'s renderer are named gaps owned by 3b |
| 3b | **The top-layer paint pass and containing block**, after the SVG lane's A1 (which also changes `painter.rs`). | Ported reftests: `top-layer-*` (stacking, nesting, position, containing block, `display: none`, parent clip, opacity, transform and overflow), `removed-element-is-removed-from-top-layer`, `element-removed-from-top-layer-has-original-position`, `modal-dialog-sibling`; hit tests of a modal dialog under a clipping ancestor and under a transformed ancestor |
| 4 | **`::backdrop`** and its UA rule. | The oracle's 15 `::backdrop` records, `click_inert` and `nested` (with PR 5); `backdrop-*`, `modal-dialog-backdrop(-opacity)`, `dialogs-with-no-backdrop`, `green-dialog-and-backdrop`, `top-layer-backdrop-remove-add-ordering` |
| 5 | **The `divui` API, events, Escape and focus.** | The oracle's pending list is empty. Rust translations name each WPT file and assert they reproduce: `dialog-showModal`, `-close`, `-close-event`, `-cancel-events`, `-cancel-preventDefault`, `-canceling`, `-return-value`, `-focusing-steps-*`, `focus-after-close`, `modal-dialog-ancestor-is-inert`, `remove-dialog-should-unblock-document`, `closed-`/`non-modal-dialog-does-not-block-mouse-events`, `inert-node-is-unfocusable` |

When T3 (RFC 0005) lands, `the-dialog-element` is measured again through it
and the gap list is updated. The components track then builds `Dialog`.

## Amendment, 9 December 2026: PR 5 as built

This adds to section 2 and the PR 5 row; nothing above changes.

**Error text.** `Error::InvalidState` keeps the three cases of section 2,
with divui's own text instead of Blink's message. The text was written by
an author who saw only the failed conditions and divui's method names, not
Blink's source or messages. The oracle records the exception's name, not
its message, so it is unaffected. divui chooses the error from the
dialog's state; the engine's error text never reaches `Display`, `Debug` or
`source()`.

**Event timing.** `toggle` and `close` are queued and fire in the
document's next turn of pending events: `Document::dispatch_pending_events`,
which is the first step of `begin_frame`. A closing dialog queues `close`
and then `toggle`, the order the oracle measured. A dialog whose `toggle`
has not fired yet when it toggles again gets one `toggle`, with the first
old state, at the end of the queue.

**Close requests.** Escape's `cancel` is cancelable only while the document
has a user activation (a press, or a keydown other than Escape) that no
cancelled `cancel` has used up. A call to `request_close` can always be
cancelled. A dialog that Escape closes gets an empty return value, as
measured; `request_close(None)` keeps it, as `close(None)` does (not
measured). Close-watcher groups and the `closedby` attribute are not
modelled.

**Gate status.** divui's test `src/dialog_oracle_tests.rs` replays the ten
scenarios that waited for PR 5 with every step. It also checks the
toggle-family events of the fifteen scenarios the engine replays. The
oracle's pending list is now `click_inert` and `nested`, which wait for
PR 4. The PR 5 PR does not include the Rust translations of the WPT files
the gate names. The dialog WPT folder is not in any local checkout, so
fetching it falls under the source-fetch rule and needs ledger rows (WPT is
BSD-3-Clause). The translations follow in their own PR, and the PR 5 row
is not met until they land.

## Amendment, 10 December 2026: the WPT translations

This adds to the PR 5 row and its amendment above; nothing above changes.

`crates/divui/tests/dialog_wpt.rs` translates the 16 files the row names,
through `divui`'s public API. The files and the three helpers they load
come from WPT at `09d377d9` (3-Clause BSD License, ledger rows in
`licensing/ledger.toml`). The test's `LEDGER` has one row for each of the
51 upstream subtests:

| Status | Subtests | Meaning |
| --- | --- | --- |
| translated | 37 | Every assertion runs; all pass. |
| partial | 2 | Passes; the assertions named in the row have no `divui` surface (`isTrusted`; a second document from `createHTMLDocument`). |
| recorded failure | 5 | Div differs from Chromium at the point the row names; the test checks that it still does and stops there. |
| not translated | 7 | The `inert` attribute (2), shadow DOM (2), the viewport's scroll position, `Object.defineProperty` on `returnValue`, and the `html` element. |

The recorded failures:

- `dialog-cancel-events`, `dialog-cancel-preventDefault` and
  `dialog-canceling` get their user activation from a click on an empty
  `<button>`. Div gives an empty button no box (no user-agent padding or
  border), so the click lands on nothing. Owner: the user-agent style
  rules for `<button>`, not the dialog. `divui`'s oracle test already
  replays the same Escape, `cancel` and activation steps.
- `modal-dialog-ancestor-is-inert`: a click on the modal dialog's inert
  ancestor reaches no listener in Div; Chromium delivers it to `document`.
  Owner: the engine's press on inert content (`div-engine`, `lib.rs`).
- `dialog-showModal`, "the most recently opened is rendered on top":
  Div ≠ Chromium in top-layer order after `removeAttribute('open')` and
  `showModal()`. Owner: the rewrite lead, with the top layer (L3b). It is
  described with Chromium's results below.

A recorded failure that starts passing fails its test until its row is
updated, so every claimed pass is measured.

**Chromium's results, measured.** None of the 16 files has an
`-expected.txt` baseline at `147.0.7727.50` (32 paths, checked with
`tools/licensing/fetch_upstream.py --classify-only`; `TestExpectations`
stays unread, since the tool refuses it). So the components lane ran the
16 files once, black-box, on 10 December 2026:

- Pinned Chrome `147.0.7727.50` (sha256 `0ba87684…`), headless, 800 by
  600 at scale factor 1, a fresh profile per file, in a network namespace
  where only loopback works (engine's checks: an outside connect fails).
- WPT's `testharness.js` at `09d377d9`, fetched through
  `fetch_upstream.py` (BSD-3-Clause through WPT's licence). The test
  driver and the reporter are the lane's own: upstream's testdriver files
  are refused by the tool. The driver follows WebDriver's Element Click,
  Element Send Keys and Perform Actions, and sends trusted input over the
  DevTools protocol.
- The kit's `SHA256SUMS` hashes to `5255d5c2…`; the results file was
  written once. Both are kept outside the repository, under
  `F:\div-out\components\`.

Every file finished with harness status OK; 49 subtests passed and 2
failed. A subtest whose run used the lane's driver (a click, `bless`,
Escape or pointer actions, in the subtest or its setup) is
driver-dependent: its result is not counted as Chromium's on its own. Each
`LEDGER` row now carries this result beside Div's:

| Chromium | Subtests | Div passes | Div recorded failure | Not translated |
| --- | --- | --- | --- | --- |
| passes | 26 | 21 (2 partial) | 0 | 5 |
| driver-dependent | 23 | 18 | 4 | 1 |
| fails | 2 | 0 | 1 | 1 |

Div's target is default Chrome 147 behaviour, the census's oracle, not the
WPT expectation. So where Chromium fails a subtest that Div passes, Div's
pass is a named fidelity gap, not a pass. Chromium fails two subtests:

- `dialog-showModal`, "the most recently opened is rendered on top": after
  `d10`'s `open` attribute is removed and `d10.showModal()` runs again,
  Chrome 147 still finds `d11` on top. Div finds `d10`, as the test
  expects. The row is the recorded failure "Div ≠ Chromium: top-layer
  order after `removeAttribute('open')` + `showModal()`", owned by the
  rewrite lead with the top layer (L3b). PR 5 changes no behaviour.
- `dialog-focusing-steps-inert`, the `show()` subtest: Chrome moves focus
  to `body` instead of leaving it on `#outer-input`. Div doesn't translate
  this file (no `inert` attribute).

Why Chrome fails these wasn't investigated. One unverified possibility:
Chromium's own web tests run with experimental features enabled, and this
run uses Chrome's defaults.

The other four recorded failures are driver-dependent rows. Chromium
passed each of them with the lane's driver, which is consistent with the
recorded gaps but not counted as proof.

**Named gaps and owners.** The empty `<button>`'s box: components, with
the user-agent rules. The click on an inert ancestor: engine. Top-layer
order after `removeAttribute('open')` + `showModal()`: the rewrite lead
(L3b).

The PR 5 row's oracle part is met (section above). For its WPT part, Div
and Chromium both pass 21 subtests without the driver, and 18 more with
it. The other 12 are named above: 5 recorded failures and 7 not
translated.

## Amendment, 10 December 2026: the dialog primitive (C2)

`div-components` now has a dialog primitive, `primitives::DialogState`, built
on the `divui` API from PR 5. Its content part is a native `<dialog>` that
the primitive opens with `showModal()` and closes with `close()`, so the
top layer, inertness, the focusing steps and focus restore described above
are what shadcn's dialog gets. It is written from the WAI-ARIA APG's
"Dialog (Modal)" pattern and the dialog element section (4.11.4) of the
HTML Standard; the ledger lists no Radix source for it. How its behaviour
compares with Radix's `Dialog` is to be measured black-box (RFC 0003).

The primitive does not use the platform's `cancel` for Escape. The cancel
event fired for a close request can only be cancelled while the window
has a history-action activation (HTML's "Close requests and close
watchers"), so a controlled dialog opened without a press would close on
Escape before its caller could keep it open. The primitive cancels
Escape's `keydown`, which then never becomes a close request, and asks its
state to close. A script's `requestClose()` still fires `cancel`, and the
primitive turns it into the same request.

Two of its parts wait on this RFC:

- **The overlay** that shadcn draws behind the dialog is `::backdrop`
  (PR 4). Until it lands, nothing is drawn there, and a real press outside
  the dialog reaches no element. The primitive's backdrop test dispatches
  the press to the dialog at a point outside its box, as Chromium
  delivers it.
- **The pixel fixtures** of shadcn's open dialog need the top-layer paint
  pass (PR 3b) and `::backdrop` (PR 4).

One new named gap was found while testing, owned by the engine: an open
`<dialog>` (opened with `open`, `show()` or `showModal()`) is 19px short
when a block child is followed by inline content. `<p>Text</p><button>Btn
</button>` gives a 57px box, where 76px is expected; the bottom padding
and border are missing. A `<div>` with the same content and the dialog's
box properties sizes correctly, and so does a dialog whose children are
all blocks. The inline content then overflows the dialog, and a click on
it reaches nothing.
