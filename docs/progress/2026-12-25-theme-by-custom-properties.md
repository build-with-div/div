# Components follow the page's theme — 25 December 2026

- Components write `var(--primary)`, `calc(var(--radius) * 0.8)` and rules on `:is(.dark *)`, as shadcn's classes do. The class `dark` on the root, or a changed token, restyles what is mounted, open dialogs and toasts included. Nothing is built again.
- `Theme::custom_properties()` gives a whole theme as one style for the root. A page without `PRESET` gets the tokens' defaults from a user-agent sheet, below every sheet of its own.
- `with_theme` stays: it builds components that keep one theme's values. `current_theme()` still gives fixed colors, `Theme::LIGHT` outside `with_theme`.
- The shadcn template sets the class instead of building the page twice.
- Found on the way and fixed: text kept the color of its last layout. A color changed by `:hover`, by `set_style` or by a transition, with nothing else changed, was not drawn. The painter now reads the text's own node.

## Evidence

- `component_states`: the values recorded in Chromium 147 for every control and state, compared as before for `with_theme`, and now for controls that are mounted in the other theme and then switched by the class.
- `page_theme` (9 tests), `every_component_follows_the_pages_class` in the gallery (all but Toast, which `page_theme` has), `text_color_repaint` in `divui` (3 tests).
- The test helper `states::translucent` takes its value from `color-mix()`, which the shadows now use. Before it scaled the alpha itself; the last bit of a float differs.

- Pictures of all 112 gallery pages (every component, light and dark, closed and open) before and after, Windows, 1x. With `with_theme`: 111 identical. Switched by the class while mounted: 107 identical; the pulsing skeletons and turning spinners (4) are caught at another moment. The page left over in both, `toast-open-light`, is the fixed text color: the hovered button's label is now `--accent-foreground` (#171717), as Chromium computes it, and was `--foreground` (#0a0a0a).

## Known gaps

- Text styled by `::first-line` or `::first-letter` still keeps the color of its last layout when a script changes the element's color and nothing else. Chrome draws the new one. Owner: inline layout.
- A theme switch runs the components' 150 ms transitions, as in Chrome.
- An app's own views in a menu or dialog built by `with_theme` see the page's `var(--…)`, not that theme's: `with_theme` writes values, not properties.
- The site's showcase, the sign-up sample and the gallery still build with `with_theme` or `current_theme()`.

## Verify

`div.py cargo <task> test -p div-components --test page_theme --test component_states`, `… -p divui --features async,http,testing --test text_color_repaint`, `… -p components-gallery every_component_follows`.

## Sources

Original work. shadcn/ui's `globals.css` and Tailwind's theme variables, already recorded as M0001 and M0002; CSS Custom Properties 1; CSS Transitions 1; CSS Cascade 5.
