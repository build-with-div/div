# 2026-12-27 — Formatted text on the clipboard

- **What works:** copy, cut, paste and drop carry `text/html` beside `text/plain` in editing hosts; a copy from the page does too. `copy`, `cut` and `paste` fire for every element, bubble, can be canceled, and carry a `DataTransfer` that a listener can fill or read, with formats of its own. `clipboard::read`, `write` and `clean_html` are public.
- **Pasted HTML is cleaned:** no scripts, event attributes, script links, frames, forms, embedded objects or addresses that load from the network. Parsing follows the WHATWG tokenizer and the tree rules for a fragment; formatting around blocks moves into them, and the insertion splits the paragraph, list item or cell at the caret in one undo step.
- **Systems:** Windows `HTML Format` with byte offsets and a registered format for an app's own data; X11 `text/html`, the text targets and `application/x-div-custom-data`, with a server timestamp, and all of them handed to a clipboard manager at exit. Encoding and decoding are pure functions with unit tests.
- **Changed on the page:** the plain text of a selection has one line break and not two between a heading or a list and a paragraph, as recorded.
- **Evidence:** `tests/fidelity/fixtures/rich-clipboard-v1`, captured twice with equal results from pinned Linux Chrome `147.0.7727.50` by `tools/qualification/capture_rich_clipboard_oracle.py`: 95 pieces of HTML parsed, 68 copies, 120 key presses, 428 pastes, 3 drops.
- **Differences to Chrome, each listed in `rich_clipboard_oracle.rs` with what Div gives:** 32 of the 428 pastes have other markup and 18 only spell the same styles differently; a copy from a `center` element writes plain `text-align: center`; copied edge spaces are plain spaces; one paste that changes nothing sends no `beforeinput`; a drop adds no spaces between words. `&notin;` and other rare named character references are not read (`html_fragment_oracle.rs`).
- **Gaps:** `<style>` in pasted HTML is not applied; box styles that a sheet sets on copied elements are left out; a drag inside one host does not move its text; text dragged in from another program; pictures and files; X11 owners that offer only `STRING`.
- **Verified:** on Windows and Linux the unit tests of the parser, the cleaning and the formats, `html_fragment_oracle`, `rich_clipboard_oracle`, `editing_host_keys_oracle`, `text_entry_oracle`, `text_selection_oracle` and `default_drag_oracle`; no failures. No layout or paint code changed.
- **Not run:** the live clipboard test (`crates/div-platform/tests/clipboard.rs`) now also round-trips HTML and custom data. It needs a display of its own, as in CI, and was compiled only.

## Sources

Original work, from the WHATWG HTML standard, the W3C Clipboard API and Input Events drafts, Microsoft's "HTML Clipboard Format" and the X11 ICCCM.
