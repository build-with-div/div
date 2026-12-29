# What Chrome prints

`chromium-linux.json` holds what the pinned Chrome 147.0.7727.50 prints for
small documents: for each page its size, its filled rectangles in the order
they are painted, its text and its links. All text is in Ahem, whose letters are squares,
so a page is rectangles alone.

It was made on Linux without a network, with
`tools/qualification/capture_print_oracle.py`, from the PDF files of the DevTools
protocol's `Page.printToPDF`. The cases are in that script, and each is
in the recording too: its style sheet, its tree and its options. The binary's
sha256 is `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`.
Two runs on 28 December 2026 gave the same file (sha256
`00d9b3c21352e1886132b4d57c607e979cf6c6bfb63528613cfdc19c9f2fdfc3`), and the
cases of the day before were as they had been.

`crates/divui/tests/print_oracle.rs` prints each case with Div and compares
every pixel. `tools/qualification/check_print_pdfs.py` compares Div's own PDF
files in the same way. `div-gaps.json` names the cases that differ and why; a
case that starts to match has to be taken out of it.
