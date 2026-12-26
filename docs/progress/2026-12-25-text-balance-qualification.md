# 25 December 2026 — Balance qualification

- Width-only balance scoring applies to paragraphs with uniform text metrics. Mixed-size or baseline-shifted inline boxes keep the earlier balancing path, which preserves the clamping interaction in the WPT subset.
- Windows `cargo test -p divui --features testing --test text_limits`: 9 passed. Partial pixel comparison with 60c0ffab at scale 1, on the `css_overflow` pages whose id has `line-clamp`: 241 exact before and after, no errors. This repaired a single lost match in the first subset run; it is not a census.
- Used the existing `text-limits-v1` Chrome 147 capture, SHA-256 `0c8e500de7f0f7a6bd98a1617cbda92e4cbbff3dc0f4111c2c02f93352768ac0`. The Ahem input hash is `b719ecb31c5b21fc573c03f6421c74ac63c271a5a3ff841e34f9705fb94b8448`; DejaVu Sans is `ae7b7855e115a5966d8b1b3f80f254ccc117ec86f9965e202ee2940453837280`. No fresh capture was run.
- Needs census: yes, wrapping, markers, and text control dimensions can change pixels. Full suite and census not run.

## Sources

Original work.
