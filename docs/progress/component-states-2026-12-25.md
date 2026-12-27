# Component states and a gallery (components, 25 December 2026)

- **States:** shadcn's `hover:`, `focus-visible:`, `aria-invalid:` and `data-[state=…]:` styles for button, tabs trigger, input, checkbox and switch are now real style rules: `:hover`, `:focus-visible` and attribute selectors that Div matches.
  - They're held in per-theme state classes such as `div-button-outline-dark`, built at runtime from `Theme` (`crates/div-components/src/states.rs`) and adopted once per document.
  - Properties a state changes left the inline styles, so the cascade orders them as in shadcn's sheet: hover, then focus-visible, then aria-invalid, then data-state, then the `dark:` overrides (a dark destructive button keeps `bg-destructive/60` on hover).
- **Replaced effects:** the input's focus/blur effect and the tabs trigger's active-style effect are gone, along with the checkbox's border-color effect.
- **Disabled:** already built, unchanged.
- **No interactive states in shadcn:** badge (hover applies only to anchors), card, label and separator.
- **Gallery:** `examples/rust/components-gallery`, every component in light and dark side by side. It opens a window with `--features windows` or `linux`, and otherwise renders `components-gallery.png`.
- **Tests:** `cargo test -p div-components --lib` 45 passed (7 new in `states`): hover on and off, the dark destructive override, link underline, a keyboard focus ring with none after a click, the invalid input's ring, and the tabs active and hover styles. `-p components-gallery` 2 passed: builds both themes, and a click updates the count.
- **Gaps:**
  - `transition-*` animations are not built.
  - `peer-disabled:` and `group-data-[disabled=true]:` on Label need sibling and ancestor selectors in state rules.
  - The checkbox's check icon is not drawn (SVG shapes, known).
- **Needs census:** no. Paint inputs change only through state rules. The resting computed values are unchanged by construction, and the pixel comparison on `next` checks that.
