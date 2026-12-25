# Styling and property reference — 25 December 2026

- Updated the guides for cascade layers, presets, selectors, value forms, layout and fonts; the styling example asserts CSS layer precedence, border-box sizing and the media breakpoint.
- Rebuilt the property table from 370 current schema rows. The CI check compares the generated JSON; a deliberately stale table was rejected locally.
- Windows: guides 29 passed; cascade oracle 1, calc literals 3, everyday CSS macros 2, style presets 10, dialog WPT 32, font-face oracle 4, form data oracle 2.
- `shorthands_oracle` passed its source-order test, but failed its 1,302-case test on `outline: auto` and `outline: 2px auto blue` (Chrome `auto`, Div `solid`). No runtime change in this part.
- Site build and Linux check of the generator were not run.

## Sources

Original work; CSS Cascade section 6.4, CSS Values and Units, and tests `cascade_oracle`, `style_preset`, `font_face_rule`, `shorthands_oracle`.
