# Accessibility: contrast themes, reading a page's text, messages (26 December 2026)

- **Contrast themes.** `forced-colors`, `prefers-contrast` and `prefers-reduced-transparency` are evaluated. While a Windows contrast theme is on,
  system colours are the theme's, an author's colours, shadows and gradients give way to them, and `forced-color-adjust` keeps them
  (`div-style/src/forced_colors.rs`, CSS Color Adjustment 1, section 3). Built-in controls, the canvas and scroll bars follow.
  `Document::set_forced_colors` does the same for a test or a preview. Linux reads the portal's `contrast` setting.
- **Page text.** Each line of the page's own text is a run with its words and the places of its characters
  (`div-engine/src/static_text_runs.rs`), where before only text fields had them.
- **Messages.** `Document::aria_notify`, the web's `ariaNotify()`, through a live region that is not on the page.
- **Canvas focus.** An element whose focus `draw_focus_if_needed` draws has the place of the path.
- **Braille.** `aria-braillelabel` and `aria-brailleroledescription` are passed on.
