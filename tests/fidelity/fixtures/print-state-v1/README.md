# What Chrome prints of a page in use

`chromium-linux.json` holds what the pinned Chrome 147.0.7727.50 prints of
small documents while a contrast theme or the dark preference is on, a box
hangs on an anchor, a popover or a dialog is open, a page is scrolled, or a
transition or animation runs. The pages are recorded as in
[`print-v1`](../print-v1/README.md): size, filled rectangles in the order they
are painted, text and links, all in Ahem.

Some cases say more. `places` is where the open popovers and dialogs are in the
window. `before` and `after` are the colour of an element, how many effects run
on it and the events it got, before and after printing. The window has no
focus, so nothing matches `:focus-visible`.

It was made on Linux without a network, with
`tools/qualification/capture_print_state_oracle.py`, from the PDF files of the
DevTools protocol's `Page.printToPDF`. The binary's sha256 is
`0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`. Two runs on
28 December 2026 gave the same file (sha256
`33227b33e346f173361b87be95819eefe9d78c8cc09df7c15de4dfc9fa1cc063`), and in
each run every case was recorded twice.

`crates/divui/tests/print_oracle.rs` prints each case with Div and compares
every pixel, the places and the events.
`tools/qualification/check_print_pdfs.py --oracle` compares Div's own PDF files.
`div-gaps.json` names what differs and why: `cases` for the pages, `after` for
the effects in the window. One that starts to match has to be taken out of it.
