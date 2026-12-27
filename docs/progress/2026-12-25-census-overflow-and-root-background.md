# 25 December — overflow replay and root background

- The two `wpt/css_overflow/overflow-alignment-00[12]-ref` builders still aborted at all four profiles after the grid rewrite. In the crashing Linux renderer each generated function reserves 9,071,096 bytes in its prologue, before it calls the engine. This is fixture construction, not recursive layout.
- The porter now batches large generated constructors into out-of-line calls, keeping mutation order and retaining the handles used by later batches. Regenerated both overflow constructors from their existing statements. No stack limit or capture changed.
- The four `wpt/css_backgrounds/background-attachment-margin-root-00[12]*` pages went from 16/16 exact on `c6e6bdd` to 0/16 exact on `7587bbac`. The alpha interpolation change landed in `42c0e857`; even equal translucent stops took the premultiplied path and rounded differently. `65a59566` already carried the repair (`14807167`): use that path only when stop alpha varies. The four pages are 16/16 exact on the tested base and on this change; no further paint edit.
- Six-page subset vs `c6e6bdd`: 22 exact, 2 different, no errors; both remaining 1.25× differences improved. The two-area subset vs `ee49379b` repaired all 8 errors and had no regressions across 5,448 comparisons.
- New codegen tests pass on Windows and Linux; the reduced `overflow_alignment_reference` rendering test and the named alignment/background tests pass on both (the Linux-only rounded-clip oracle ran only on Linux).
- Open: at the 1280×720 1.25× profile, the two overflow references still differ by 112,620 and 117,938 pixels respectively. This predates the stack repair and is an engine fidelity gap. No full census run.

## Sources

Original work. Pinned Chromium 147 WPT frames; CSS 2 §§11.1.1 and 17.5.2.1; CSS Images 4 §3.4.2.
