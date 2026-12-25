# Canvas game sample (25 December 2026)

- What: new example `examples/rust/canvas-game` ("Ember Catch"), an original arcade game: catch falling embers, dodge cinders, three lives, Space starts and restarts.
- How: a `<canvas>` redrawn every frame through `HtmlCanvasElement::draw_every_frame` (a `requestAnimationFrame` loop); keydown/keyup on the document hold the direction keys; a 10 ms fixed-step simulation with a 250 ms stall cap, drawn interpolated between the last two steps; a seeded xorshift32 generator (no new dependency); score and lives as canvas text.
- Tests (headless, `cargo test -p canvas-game`): a scripted round with seed 2025 that checks the first pieces, the basket position after held keys, an interpolated half-step draw, the catch, game over and the restart against values derived in the test from the rules (the test re-implements the generator), and reads pixels back with `getImageData`; plus unit tests of the fixed step and the basket walls.
- Workspace: member added to the root `Cargo.toml`, `[[package]]` entry added to `Cargo.lock` by hand; `fuzz/Cargo.lock` and `site/showcase/Cargo.lock` list no workspace examples, so they need no entry.
- Sources: Original work.
- Clean-up: the bitmap is a fixed 480x360, so it is scaled (soft) on a display above 100 %; no pause on blur; colours and layout constants live in `main.rs`.
- Needs census: no (a new example only; no engine, style, layout, text or paint change).
