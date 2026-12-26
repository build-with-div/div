# 2026-12-26: caret keys, joined lines and Ctrl+A in `contenteditable`

**What an app saw**

- Arrows, Home and End did nothing in an editable element, or scrolled the page. Shift with them selected nothing. Only the mouse moved the caret.
- Enter, then Backspace left the empty line there. Backspace at the start of a second line did nothing when the first line was bare text. Typing, Delete, cut or paste over such lines, or over an empty paragraph, was dropped.
- Ctrl+A also selected the page around the element, and what was typed afterwards was lost.

**Cause**

- No key moved a collapsed page selection: the text-field path covers fields only, and the page path only extends a range.
- An edit gave up when a joined block was the host itself, was blank, or was not a sibling of the other one.
- Table cells had no lines of their own, so a key ran from one into the next.
- Ctrl+A knew fields and the page, not a focused host. A drag had the same fault: it could end outside the host, and the next key was then dropped.

**Repair**

- `editing_moves.rs`: the places where the caret of a host can stand, and all caret keys on them, inside the host: by character, word, line, paragraph, page and to the edges, with Shift, in right-to-left blocks, past images and noneditable elements, and with the end of a wrapped line told apart from the start of the next one. Ctrl+A selects the host's content.
- `editing_joins.rs`: a deletion over several lines keeps one line's block, moves what is left of the last line into it and removes the blocks that are empty. Where everything goes is decided before anything changes, also when blocks are inside `<span>`, `<b>` or `<a>`. White space between blocks in the source is not text, and a key looks only at a node's two neighbours to tell.
- `editing_cells.rs`: a table cell or caption has its own lines. No key at a caret joins two cells or removes one. A range over several cells empties them; rows after the first one that it empties and tables that it covers whole go away, as in Chrome. Enter in a cell adds a line to it.
- A drag that began in a host ends at the nearest place in it while the pointer is outside, and at the near edge of a noneditable element while it is over one. An end that a script put outside counts as the edge of the host on that side. If the selection starts before the host, a key sends no `beforeinput`.
- What is typed after a deletion is undone together with it. An edit that ends in an error is taken back whole, and an edit that stops after its deletion keeps its place in the undo history.

**Evidence.** `moves-linux.json` holds 458 cases (1,869 steps) of the pinned Linux Chrome 147.0.7727.50, taken offline and headless with `capture_editing_host_keys_oracle.py --moves-output`; two passes in each run agreed. `chromium-linux.json` and `carets-linux.json` are unchanged. The replay compares elements, text, selection and events after each step, and where a page scrolls only whether it did. 407 cases match. The other 51 are in the test's list `KNOWN_GAPS`, which has to name exactly the cases that differ.

The first recording of the drags was wrong: the capture sent the pointer's moves without the button that was down, and Chrome does not take those for a drag. `capture_touch_and_caret_oracle.py` now names the button, and the drags were recorded again, with three inside the host as a control. The other 169 cases of that time came out the same, and so did `hover.json` and `removal.json` of `touch-and-caret-v1`, the other recordings with a held button.

`any_key_in_any_host_can_be_undone` presses 25 random keys in each of 150 random hosts with tables, lists, blocks inside inline elements, white space and noneditable elements: no key fails, undo brings the original back, and no key at a caret changes the number of cells. 

The review pressed other keys, pastes, compositions and drags in over 20,000 more random hosts, and also compared every letter outside the selection. That found edits that took something beside the selection, or dropped what was typed. They are repaired, and the cases `behind-*`, `beside-*`, `chip-*` and `paste-*` record them:

- An edit from just behind a rule or a noneditable block took that element too. It now begins at the next line, as in Chrome.
- A range over a table together with an empty block before it, a second table, or a rule or noneditable block after it lost text beside the table, or what was typed. A range over a table in the middle of a line put the rest of the line behind the next table.
- Shift+Enter before a noneditable element put the caret into it, and the next letters were dropped. The same before a table, and with hidden text.
- Pasting several lines before a table split the table. Pasting them after a `<br>` in an inline element put them at the start of the line before.
- `<hr>` could take the caret and text.

**Verify:** `cargo test -p divui --features async,http,testing --test editing_host_keys_oracle`

**Run on Windows:** 21 `divui` suites about editing, selection, focus, dragging and scrolling: 75 passed, 3 ignored there (Linux pictures). **On Linux:** `editing_host_keys_oracle` with the caret pictures, `editor_oracle`, `text_selection_oracle` and `touch_and_caret_oracle`: 30 passed, none ignored. Not run: the whole suites and the pixel census. The census is needed, because the caret and the edited content paint.

**What is left**

Recorded, and in the list of gaps in the test:

- Beside a table: Backspace in the text after it does nothing; Chrome takes the text out of its paragraph, and Ctrl+Backspace moves it into the last cell. Delete before a table does nothing; Chrome selects the table. The arrow keys skip Chrome's stop before a table. At the end of a caption, and in bare text after a table, Chrome sends an `input` event for a key that changes nothing.
- Pasting two lines into a cell puts a `<br>` between them; Chrome makes further cells.
- Joining lines inside inline elements: where the second block follows text in the same `<b>` or `<span>`, Chrome takes the joined text out of that element, and it splits a link around a heading. Chrome also drops a `<span>` whose class or place gives the text no style, writes a `<span>` in place of a repeated `<sub>`, and keeps the style of deleted text for what is typed next. The text and its order are the same.
- Spaces: a space typed at the end of a line stays plain; Chrome writes `&nbsp;`. Joining `<p>ab </p><p>cd</p>` keeps the space; Chrome drops it.
- Enter at the end of an `<h1>` makes another `<h1>`; Chrome makes a `<div>`. Enter at the end of bare text before a `<div>` gives other markup. What is typed after Enter is undone by itself; Chrome undoes both together.
- Text typed at the end of a link goes inside it; Chrome puts it after.
- An image alone in a paragraph has other caret stops.
- Enter or Shift+Enter before a noneditable element at the end of a line adds one `<br>`; Chrome adds two (`chip-*`).
- After a range over whole tables Chrome keeps an empty heading before them, or a blank line in their place (`beside-*`). Several lines pasted before a table or after a `<br>` in an inline element leave that element around other parts (`paste-*`). The text and its order are the same.
- An input method that starts with a selection ending inside a noneditable element writes beside the selected text and does not replace it. No recording.
- Right Arrow from a caret that a script put into the `<br>` of a blank line moves it to the start of the line.

Not in the replay:

- Enter in an empty list item adds another item; Chrome leaves the list.
- Enter at the end of a line that is all `<b>` starts a plain line; Chrome keeps the bold. The same after the whole of such a line is deleted and typed anew.
- The replay leaves attributes out, so it does not show whether Chrome changes any when it joins two kinds of block.
- After pasting text without a line break over bare text and part of the next block, starting inside the bare text, Chrome's caret is one character further left than Div's.
- A caret between left-to-right and right-to-left text on one line, vertical text, and how far Page Up and Page Down go in a host that scrolls itself have no recording. The page keys use the distance recorded for text areas.
- With the caret inside a noneditable element (a click there), typing does nothing, as in Chrome. That the caret keys do nothing there either has no recording.
- A script can put the caret between the cells of a table. What is typed there stays there, and Backspace or Delete can take apart a table that has text in place of cells. A range that starts before a rule or noneditable block at the start of a cell and ends in another cell takes no edit.
- No stop for the caret beside `<hr>` or a noneditable block; deleting beside one works.

## Sources

Original work. The expected behaviour is observed in Chrome and listed under F0037 in `licensing/ledger.toml`.
