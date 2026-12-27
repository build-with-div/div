# Content that leaves, and content that is hidden (26 December 2026)

**A field that saves on `blur` lost its text.** An inline editor in a `Show`
branch, with its draft in a signal of the branch, closed on Enter: `blur` ran
after the branch's signals had been freed, so reading the draft panicked and
the title was not saved. `DynChild`, `PresenceFor`, `PresenceShow`,
`ErrorBoundary` and a second `mount` did the same. `For` did not.

- *Cause.* They disposed the scope first and removed the elements after it, and
  it is the removal that sends `change`, `blur` and `focusout`.
- *Repair.* One function, `runtime::end_content`, ends such content: the focus
  leaves it, then its effects stop and its cleanups run, then its nodes go, and
  its signals and memos are freed last. If a listener or a cleanup puts the
  focus back inside, those last events find the state too. `DynChild` now keeps
  its content in a scope of its own, as `Show` does. A cleanup that panics no
  longer leaves the old elements on the page. When a last event or a cleanup
  panics, a `DynChild` still builds its next content, and a `Show` shows
  nothing until its condition changes again.
- *Order an app can see.* The last events now come before `on_cleanup`; it was
  the other way round. In a `For`, a cleanup still finds its row removed; in the
  others the elements are still there, as before.
- *Test.* `divui/tests/leaving_events.rs`.

**A tab came back broken when its content had changed meanwhile.** A `Show` that
flipped in a hidden tab stopped the app on return, rows added later came first,
and `"Press "<kbd>"Enter"</kbd>" to save"` read "Press  to saveEnter".

- *Cause.* A hidden panel gave away its child elements but kept its text. A
  `Show`, `For` or `DynChild` ends at an empty text node, so its elements and its
  end were in two places, and the panel held handles of elements that were gone.
- *Repair.* All child nodes move to an element outside the document and back, in
  order. As before, a hidden panel has no elements, as Radix unmounts them.
- *The same in Command.* A search sorts the items by moving elements only, so
  a row that a `For` added afterwards came first. Text now keeps its place.
- *The others.* Collapsible, Dialog, Sheet, Popover, HoverCard, Tooltip and
  DropdownMenu are in the test and were right. Accordion, NavigationMenu,
  Sidebar, Resizable, AlertDialog, Select, ContextMenu and Menubar hide or move
  their content as a whole; that was partly read in the code and not tested.
- *Test.* `div-components/tests/hidden_content.rs`.

Verify: `cargo test -p divui --features testing --test leaving_events` and
`cargo test -p div-components --test hidden_content`.

Left:
- The children of a hidden tab, like a closed popup, are outside the document
  and are not destroyed when the component goes away. New with this change: the
  empty `div` that holds them stays too, one for each `TabsContent`, also for a
  tab that was never hidden.
- The primitives' checkbox and radio `indicator` builds its content in the run of
  an effect. State made there ends when a checkbox goes from indeterminate to
  checked, though the indicator stays. The styled parts have no state in it.
