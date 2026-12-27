# Three small apps, and what was awkward in them (27 December 2026)

`examples/rust/notes`, `settings` and `log-viewer`: each under 300 lines of Rust in one file, with a style sheet and headless tests that use its controls. They use only the public interface of `divui` and `div-components`. A guide page shows each one from the tested file (`site/src/components/AppSource.astro`).

**Verify.** `cargo test -p notes -p settings -p log-viewer`.

## What was awkward or impossible

In the order an app's author would meet it. "Way round" is what the examples do.

1. **A component's own styles win over a style sheet.** They are inline, so `.app form { padding-top: 12px }` does nothing, without a word. `class` and `style:` don't work on a component either. Way round: an element of one's own around it, or `ref` with `apply_style`.
2. **A text field cannot start with a saved value.** `default_value` of `Input` and `Textarea` is a `&'static str`. Way round: `ref`, then the `value` attribute in an effect (`saved` in settings).
3. **A text field cannot follow a signal.** `Input` has no `value`, though `Switch`, `Select` and `Tabs` take a signal through their state. Way round: `ref` and `set_control_value` (the search field in notes).
4. **Reading what was typed takes three steps.** `event.target()`, then `control_value()`, which is a `Result` of an `Option`. Two of the apps have the same helper for it.
5. **No ready-made list for many rows.** `For` builds every row it is given. The log viewer does it by hand: the row range, a `ResizeObserver`, absolute places, and only for rows of one height.
6. **Shortcuts without a menu bar are raw `keydown` events** on the document, with the modifiers as an `i32` to compare with `Modifiers::CTRL.bits()`. A letter comes in the case it was typed in, so Caps Lock breaks a match on `'s'` alone; the cookbook's shortcut recipe had that mistake and is corrected. They arrive while a modal dialog is open, so the app has to ask the dialog's state. Shortcuts with names exist only as part of the menu bar.
7. **"Follow the system" has to be written for the components.** They have the class `dark` and nothing that sets it. Way round: `match_media`, a signal and an effect (`follow_look` in settings, 15 lines).
8. **Resetting a form returns a switch to what it was when it was made,** and there is no way to say what the saved value is, as the `value` attribute does for a text field. The network tab has no "Undo changes" for that reason.
9. **`Field` runs its `validate` for a disabled control too.** HTML leaves disabled controls out of validation. Way round: the check looks at the switch first.
10. **`Input` has no `max_length`** (it has `min_length` and `required`). Way round: `validate`.
11. **`Textarea` is as high as its text** and cannot fill a window. Way round: a plain `<textarea>` with the app's style.
12. **`TestApp::mount` waits until the view's tasks have ended,** so a view cannot start one that never ends. Way round: `main` starts it beside the view, and a test after mounting.
13. **Three calls before the first component looks right:** the preset on the `App`, `register_fonts` and `adopt_stylesheet` on the document.
14. **Nothing helps with an app's own files.** `div::paths` says where they go. Settings as text, and writing without leaving half a file after a crash, are the app's work, twice here.
15. **New elements are expensive with the components' preset,** and a scrolled list is all new elements. The numbers are below.

## Cost of a row

Release build, Windows, headless, medians of 40 frames from a temporary test that is not kept, one run on a machine with other builds. A row is three elements.

| In the log viewer | ms |
|---|---|
| Frame that brings in 3 new rows | 11.5 |
| 10 new rows | 26 |
| 50 new rows (a page) | 124 |
| 3 lines added in follow mode, all of it | 47 |
| A key in the filter, the rows in sight stay | 10 |
| A key in the filter, all rows change | 140 to 280 |

A debug build took about 1,000 for a page.

Where it goes, per element, the best of five rounds of 50 plain `div`s in an otherwise empty page:

| | no preset | `BROWSER` | the components' `PRESET` |
|---|---|---|---|
| Create it, not in the page yet | 0.005 | 0.011 | 0.06 to 0.10 |
| Add a class no rule names | 0.001 | 0.001 | 0.001 |
| Add a class whose one rule has one plain declaration (`color: red`) | | | 0.44 to 0.50 |
| The same with `var()` (`color: var(--muted-foreground)`) | | | 0.14 to 0.19 |
| Append it to the page | 0.010 | 0.016 | 0.11 to 0.18 |

So one plain declaration costs an element more than everything else, and more than one with `var()`. The cause is somewhere in the resolving of a single element's cascade (`publish_native_cascade` in div-engine) and was not looked for further. The app does two things about it: the font is set on the box around the rows, not on each row (the page of 50 went from 184 to 124), and in follow mode the filter doesn't go to the top first.

Rows in the flow of one box that moves were tried in place of absolute ones. They were slower for small steps: 42 for 3 new rows.

## Limits of the apps

Notes and the log viewer are always light.

- **Notes** reads all files at the start and writes on the UI thread. Every note in the list has elements. In one headless release run on Windows, 300, 1,000 and 3,000 notes took 2.7, 8 and 30 seconds to open, and a key in the editor 30, 140 and 490 ms: one changed title costs more, the longer the list is. A changed file gets `\n` as its line break.
- **The log viewer** keeps the whole log in memory, shows a file's last line once a line break follows, selects text only in the rows that are there and reads only UTF-8. With 1,600,000 rows it still follows the end. Rows past 33,554,428 pixels (1,677,721 rows) fall on one place, because a length in CSS goes no further, so follow mode no longer shows the newest line there.
- **Settings** writes its file anew with each change: comments and the order of the lines are lost.

## Sources

Original work.
