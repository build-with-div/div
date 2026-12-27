# Modal Popover (2026-12-25)

`PopoverOptions::modal` and the styled `Popover`'s `modal` prop (shadcn
passes `modal` through to the root). The behavior follows Radix's documented
`modal` ("interaction with outside elements will be disabled and only popover
content will be visible to screen readers") and the APG's modal dialog,
written in `crates/div-components/src/primitives/popover.rs`; no Radix source
was read. While open:
- Tab and Shift+Tab wrap inside the content.
- The body has `pointer-events: none` and the content `auto`. A press
  outside reaches nothing but still closes the popover, and focus returns to
  the trigger.
- Every sibling of the content and of its ancestors gets
  `aria-hidden="true"`; elements that already had it keep it.
Closing, or removing the component, undoes all of it.

Verification: `cargo test -p div-components --lib -- popover` gives 10
passed. The new `a_modal_popover_holds_focus_and_the_page_while_open` covers
the Tab wrap both ways, `aria-hidden` (an element that already had it keeps
it), an outside click that closes without reaching its target, and the page
working again after closing.

Gaps:
- No scroll lock (Radix also locks the page's scroll).
- A select or menu opened inside a modal popover gives the body back its
  pointer events when it closes, because `Popup::release` removes the body's
  `pointer-events` unconditionally.
- No Chrome comparison yet: the runner popup fixtures are non-modal.
