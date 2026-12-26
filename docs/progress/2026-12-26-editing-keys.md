# 2026-12-26: caret keys, joined lines and Ctrl+A in `contenteditable`

**What an app saw**

- Arrows, Home and End did nothing in an editable element, or scrolled the page. Shift with them selected nothing. Only the mouse moved the caret.
- Enter, then Backspace left the empty line there. Backspace at the start of a second line did nothing when the first line was bare text. Typing, Delete, cut or paste over such lines, or over an empty paragraph, was dropped.
- Ctrl+A also selected the page around the element, and what was typed afterwards was lost.

**Cause**

- No key moved a collapsed page selection: the text-field path covers fields only, and the page path only extends a range.
- An edit gave up when a joined block was the host itself, was blank, or was not a sibling of the other one.
- Ctrl+A knew fields and the page, not a focused host. A drag had the same fault: it could end outside the host, and the next key was then dropped.

**Repair**

- `editing_moves.rs`: the places where the caret of a host can stand, and all caret keys on them, inside the host: by character, word, line, paragraph, page and to the edges, with Shift, in right-to-left blocks, past images and noneditable elements, and with the end of a wrapped line told apart from the start of the next one. Ctrl+A selects the host's content.
- `editing_joins.rs`: a deletion over several lines keeps one line's block, moves what is left of the last line into it and removes the blocks that are empty. White space between blocks in the source is not text.
- A drag that began in a host stays in it, and an end that a script put outside counts as the edge of the host on that side. If the selection starts before the host, a key sends no `beforeinput`.
- What is typed after a deletion is undone together with it.

**Evidence.** `moves-linux.json` holds 181 cases (888 steps) of the pinned Linux Chrome 147.0.7727.50, taken offline with `capture_editing_host_keys_oracle.py --moves-output`; two passes in each run agreed. `chromium-linux.json` and `carets-linux.json` are unchanged. The replay compares elements, text, selection and events after each step, and where a page scrolls only whether it did. Before the repair 159 of the first 175 cases differed; now none of them all does. Six cases with a noneditable element under the pointer came later.

**Verify:** `cargo test -p divui --features async,http,testing --test editing_host_keys_oracle`

**Run on Windows:** 15 `divui` suites about editing, selection, focus and scrolling: 80 passed, 3 ignored there (Linux pictures). Library tests of `div-engine` and `divui` about carets, selection and scrolling: 66 passed. Not run: the Linux tests, the whole suites and the pixel census. The census is needed, because the caret and the edited content paint.

**What is left**

- Enter in an empty list item adds another item; Chrome leaves the list.
- Enter at the end of a line that is all `<b>` starts a plain line; Chrome keeps the bold. The same after the whole of such a line is deleted and typed anew.
- The replay leaves attributes out, so it does not show whether Chrome changes any when it joins two kinds of block.
- After pasting text without a line break over bare text and part of the next block, starting inside the bare text, Chrome's caret is one character further left than Div's.
- A caret between left-to-right and right-to-left text on one line, vertical text, and how far Page Up and Page Down go in a host that scrolls itself have no recording. The page keys use the distance recorded for text areas.
- With the caret inside a noneditable element (a click there), typing does nothing, as in Chrome. That the caret keys do nothing there either has no recording.
- No stop for the caret beside `<hr>` or a noneditable block; deleting beside one works.

## Sources

Original work. The expected behaviour is observed in Chrome and listed under F0037 in `licensing/ledger.toml`.
