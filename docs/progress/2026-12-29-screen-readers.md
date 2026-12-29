# Screen readers and input methods, 29 December 2026

Run 52485209963 of [Screen readers and input methods](../../.github/workflows/assistive.yml)
started before the repairs below. The Ubuntu job stopped during installation.
The first Windows comparison is below.
[CI](../CI.md#screen-readers-and-input-methods) describes the inputs and artifacts.

- The eight scenarios in `tools/assistive/steps` pair six desktop demos with
  the HTML in `tools/assistive/pages`. NVDA 2026.3.3 and Ubuntu's Orca are
  selected by default. The reference browser is Chrome for Testing
  147.0.7727.50. Narrator's last-phrase check is optional.
- `tools/assistive/input_methods.py` tries Japanese and Chinese in
  `examples/rust/input-methods`. Review both the pictures and the positions
  alongside the events. A successful event check alone says nothing about
  the underline or where the candidate window appeared.
- Windows checks passed with `cargo check --locked --features windows -p components-gallery -p markdown -p signup -p settings -p log-viewer -p todo -p input-methods`
  and `cargo test --locked -p input-methods` (one headless test).
  `python -m unittest discover -s tools/assistive -t .` passed 20 tests on
  Windows. The Unix socket test was not run. The workflow YAML and Windows
  input script parsed. A separate Bash syntax check of the original `linux.sh` passed.

## First NVDA comparison

Run 52485209963 paired NVDA 2026.3.3 on Windows Server 2025 with the
`0852b173` programs and Chrome for Testing 147.0.7727.50. Of 360 paired
steps, 148 were identical and 212 differed. This includes identical silence
and even the same failed search at Markdown 66. None of these recordings
is an approved baseline.

Numbers below are the entry numbers from `nvda/differences.txt`, including
headings in the numbering. Each difference appears once, by primary cause.
When a search lost its target, subsequent keys on different controls count
as driver failures until the sides agree on focus again. Some attributions
remain provisional until the repaired run. **A** is a Div implementation
fault. **B** is a demo or reference page problem. **C** is a driver problem.
**D** is a platform difference, including native adapter limitations and
the reader's document navigation in Chrome.

| Scenario | Equal | Differ | A | B | C | D |
| --- | ---: | ---: | --- | --- | --- | --- |
| gallery-choices | 16 | 31 | — | 13 14 21 22 23 27–31 34 41–43 45–46 49–50 55–56 58 | — | 1 6–8 18 35–38 48 |
| gallery-dialogs | 19 | 26 | — | 7 10 12 20 27 | 16–17 32–33 36–37 39–40 43–46 48 50 52 | 1 9 18 23 28–29 |
| gallery-menus | 15 | 30 | — | 7 9 11 22 25 27 32 34 36–37 47 48 | 38 40 42–43 | 1 8 13–14 17 19–21 23 28 33 49–51 |
| log-viewer | 7 | 17 | — | — | 3–6 11–16 | 1 19 21–22 24 26–27 |
| markdown | 31 | 37 | 38 | 28–30 32–34 | 4–25 58 | 1 59–64 |
| settings | 15 | 27 | — | — | 23–29 31–34 37–45 | 1 3–7 9 |
| signup | 25 | 29 | — | 43 45 50 56 | 28–29 | 1 3–4 7 9 16–18 24–25 31 34 36–39 42 44 46 48 51–52 57 |
| todo | 20 | 15 | — | 27 29 33–35 | — | 1 3–4 17–18 36–40 |
| Total | 148 | 212 | 1 | 53 | 74 | 84 |

### What affected users most

1. **Invalid inputs.** NVDA omitted “invalid entry” even though the controls
   had error descriptions. The adapter limitation is below. Settings 45 was
   on the wrong form, so it cannot establish another missing state.
2. **Lost focus and missing names.** In Todo, removing the last item returned
   focus to the window. Removal now focuses the next remove button, the
   previous one at the end, or New item when empty. The old gallery had
   unnamed dialog fields and no current navigation state. Those were repaired
   in `504f2c79`. The gallery now has a single main landmark. In the palette,
   step 40 also exposed an unnamed Div dialog independently of Chrome losing
   focus. The title and description were outside the modal subtree. The
   shared component now puts them inside. The opener uses DialogTrigger.
3. **Editing.** The original Markdown demo trapped Tab. The earlier repair
   exposes the escape sequence and pressed states. At 38, Ctrl+Right from
   “Buy *fresh*” stopped at byte 3 instead of the asterisk at byte 4.
   Windows apps now use the next word start for forward movement in text
   controls. Deletion and standalone engine defaults are unchanged. This
   finding covers text controls, not arbitrary rich editing hosts.
4. **Repeated errors.** Signup 43 and 56 changed the error on each prefix
   before @. The native message included that prefix. At 45 and 50 the
   message included the password length. The page kept one message per
   constraint. The existing form already suppressed equal messages, as the
   password mismatch at 52 illustrates. Signup now supplies a stable
   `Field.invalid_message` for both fields. Empty required fields, custom
   errors and server messages keep their specific wording. A reader can
   still announce a changed description as well as a live alert.
5. **Different examples.** Compact was disabled in the real radio group.
   Down correctly skipped it and wrapped to Default. The HTML now disables
   it too. The first theme select has three ungrouped choices. The reference
   had the second select's disabled fourth option and group. Both sliders
   now start at 20 and 70. Menu shortcuts have a separating space. Each
   reference toast is a polite atomic status, like its counterpart in Div.
   The log had the same six lines, DEBUG and Follow on. Chrome's first Tab
   reached At least, one step ahead of Div. Both now seek Filter lines.
6. **Driver drift.** The Settings search accepted the Profile panel at 23.
   It now requires the tab role with Profile or Appearance. The Chrome
   infobar took focus in dialogs and Log Viewer. Chrome now starts with
   `--test-type` and `--disable-infobars`, and the affected pages cycle Tab
   within the page or open modal at the boundaries. Markdown starts without
   HTML autofocus, like the desktop toolbar walk. For the editor and open
   selects, NVDA's pass-through command sends Escape to Chrome. Confirm the
   actual bar and focus behavior on a fresh run.
7. **Document speech.** The browser reads the document on entry and can
   read through sections, cells and list markers. Window and object review
   in an app follow a different hierarchy. Repeated tab selections, expanded
   announcements and the extra language announcement at Log Viewer 19
   remain observations. Identical key events do not guarantee identical
   speech.

### What the adapters receive

These are source findings for the locked versions. The AT-SPI column is
not an Orca recording. W denotes `accesskit_windows 0.35.0/src/node.rs`.
U denotes `accesskit_atspi_common 0.20.0/src/node.rs`, used by
`accesskit_unix 0.23.0/src/atspi/interfaces/accessible.rs:121–134`.
The Windows property table is at W 1308–1334. Linux states start at U 301
and attributes at U 415. T denotes `crates/div-engine/src/accessibility_tree.rs`.

| Information | Div to AccessKit 0.25.0 | Windows UI Automation | Linux AT-SPI |
| --- | --- | --- | --- |
| Invalid | T 627–665 sets Invalid, confirmed on signup after submit | No IsDataValidForForm or invalid entry in AriaProperties (W 437 onward) | No INVALID_ENTRY state or invalid attribute |
| Switch | Switch with Toggled, T 659 and 863 onward | Button and Toggle on/off, AriaRole switch (W 102, 370, 576–587). LocalizedControlType reads only an explicit role description (W 267–271), absent here. NVDA says toggle button and pressed. | ToggleButton with Pressed (U 115, 336, 369–372) |
| List size | List with size and positioned items, T 1258–1314. Todo changes from 3 to 4. | List and ListItem, PositionInSet and SizeOfSet on members (W 69, 97, 689–693). No direct count on entering the list. | List and ListItem with posinset and setsize on members (U 193–198, 397–425) |
| Heading | Heading, zero-based level 2 for h3, T 649–650, 791 | Text, AriaRole heading, Level 3. AriaProperties uses the raw level (W 149, 322, 500, 695). No HeadingLevel property. | Heading (U 179), no level attribute |
| Textarea | MultilineTextInput, `accessibility.rs:707` | Edit, textbox, multiline in AriaProperties (W 80, 377, 504) | Entry with MultiLine (U 262, 355–356) |
| Combo popup | ComboBox and HasPopup Listbox on the tested triggers, T 842–860 | ComboBox, haspopup=listbox in AriaProperties (W 122, 485–495) | ComboBox (U 118), no popup kind |
| Current item | AriaCurrent for the repaired gallery, T 696 onward | current in AriaProperties (W 466 onward) | No current attribute |
| Main and navigation | Main and Navigation, `accessibility.rs:779–783` | Groups with AriaRole main and navigation (W 158, 167, 330, 340). No LandmarkType. | Both Landmark (U 209, 219), no separate subtype |
| Settings panel | TabPanel named Profile, `aria.rs:98` | Pane with AriaRole tabpanel (W 200, 374) | ScrollPane (U 256) |
| Menu check and radio | MenuItemCheckBox and MenuItemRadio | CheckBox and RadioButton with corresponding ARIA menu roles (W 163–164, 337–338) | CheckMenuItem and RadioMenuItem (U 215–217) |
| Placeholder | Placeholder remains present, T 770–775 | HelpText (W 427, 1313) becomes available again as Todo clears the text | placeholder-text (U 415–419) |

`accesskit_consumer 0.39.0/src/node.rs:629–640,834–838` looks up size
on ancestors and exposes a placeholder only on an empty text input. The
placeholder after adding an item is consistent with that transition. Email
had both a description and a placeholder. NVDA omitted the latter. No
adapter limitation was disguised by appending role or state to a label.

### Windows language setup

On the server image, both Basic installs reported no restart and both
language lists lacked a TIP. No Windows composition trial ran. The new
40-minute `windows-11-arm` job takes the same x64 builds for Narrator and
the IMEs. It logs all matching capabilities before and after, requests
only missing Basic features and adds a Microsoft input profile only if
the language has none. The configured fallback profiles are

- Japanese IME `0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}{A76C93D9-5523-4E90-AAFA-4DB112F9AC76}`
- Microsoft Pinyin `0804:{81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E}{FA550B04-5AD7-411F-A5AC-CA038EC515D7}`

The client image and both profiles still need a hosted run.

## Ubuntu package failure

Ubuntu 24.04 had no `ibus-anthy` package. Neither Orca nor IBus ran in
52485209963. The repository offered `ibus-mozc` 2.28.4715.102+dfsg-2.2build7.
The driver now selects `mozc-jp` for Japanese and `libpinyin` for Chinese.
It installs the Mozc engine configuration with `active_on_launch: True`
before starting IBus and saves the engine list in `ibus-engines.txt`.
Each install prints package policy and lists missing candidates. Orca and
IBus install separately so either driver can run if the other install fails.
The second Linux trial, 52490325312, is pending review.

After the switch, `python -m unittest discover -s tools/assistive -t .`
passed 24 tests on Windows. The Unix socket test was not run. The new tests
use simulated package and IBus commands. The workflow YAML parsed. The
updated Bash script and the engines were not run locally.

## Headless reproductions and repairs

Each of these failures reproduced before the corresponding repair.

- Markdown kept focus on Tab even after Escape. The next Tab or Shift+Tab
  now leaves the editor. Another editing key disarms the shortcut. Tab still
  indents. The accessibility tree contains the exit hint as the description
  of “Markdown text”. The hint was missing before.
- Both gallery field helpers rendered a sibling label without a target.
  The component already accepted `html_for`. The helpers now use it and keep
  IDs distinct across themes. Two fields with the same caption each have
  their own accessible name. In div-components the command search box now
  shares the configured list label and empty results have a status role.
- Markdown’s view and theme buttons lacked pressed states. So did motion
  and drawing controls. The drawing swatches now have names, Log Viewer
  reports the filtered list length instead of an unknown count, and search
  fields have explicit names. Demo result messages use status regions and
  the chat announces additions to its message list. Adding a status role
  to the gallery menu changed both recorded component trees. The menu now
  announces each action with `aria_notify`, including repeat choices. The
  reference page uses `document.ariaNotify`. The original tree checks pass
  without changing the recorded fixtures.
- The platform dropped both endpoints of a native preedit selection. Moving
  the caret through “日本” left the input method’s rectangle fixed in all
  three editors. The window now passes UTF-8 offsets through divui to the
  engine. It keeps the full replacement range separate from the visible
  selection. At offsets 0, 3 and 6 the painted caret moves to three distinct
  columns matching the reported rectangle in an input, a textarea and a
  contenteditable element. The tests also cover a selected range after a
  prefix, cancellation, line stripping and undo. The operating system’s
  placement of a real candidate window remains unverified.

## Event order

For all three editors the nonempty previews and final replacement follow
UI Events and Input Events Level 2. A single `compositionstart` precedes
the updates. Each `compositionupdate` and `beforeinput` sees the previous
value. The edit happens before `input`, which sees the replacement. Both
input events are noncancelable, use `insertCompositionText` and have
`isComposing` set. The final `input` precedes `compositionend`. The platform
observer gets one update per native preview, including moves within the same
text. These tests inject IME events and do not establish native key timing.

The text-control path still treats an empty preview before commit as a
clear without an extra input pair. The recorded Chrome comparisons retain
their existing named differences for line breaks, cancellation, undo and
blur during commit in `crates/divui/tests/text_entry_oracle.rs`.

## Verification

Windows passed 40 focused platform, engine and divui tests, including the
recorded Chrome text-entry and editing-host checks. The Linux-only caret
pixel comparison was not run on Windows. The component and demo filter
passed 23 div-components tests and four gallery and Markdown tests.
The demo run passed 74 tests including those four. Six menu and component
checks passed, including the existing Chrome accessibility tree comparison.
Both divui notification tests passed. The reference menu script produced
two notifications for two identical actions in a JavaScript mock. Browser
execution of that change is pending.
The disconnected live-chat view passed its accessibility test. Its two
socket tests were not run.

All five Linux test commands on `504f2c79` passed. They used the commands
below with the Linux features, combining the notification checks and
`reading_text` target with the first command. That run passed 41 tests,
including the Linux-only Chrome caret pixel comparison and all four
`preedit_cursor` tests. The component filter passed 27, the additional menu
and component checks passed six, the demo run passed 74 and the disconnected
live-chat test passed. These counts overlap. The two socket tests were not run.

```text
cargo test --locked -p div-platform -p div-engine -p divui --features div-platform/windows,divui/windows,divui/testing --lib --test text_entry_oracle --test preedit_cursor --test input_events_app --test v02_conformance --test native_focus --test editing_host_keys_oracle --test form_controls_under_change --no-fail-fast -- preedit ime_ composition editing_host_caret the_window_loops_application_passes_on_every_method text_editing_uses_grapheme_boundaries_and_supports_undo platform_observer_can_mutate a_window_without_the_focus text_entry_matches_chromium editing_host_keys_match_chromium
cargo test --locked -p div-components -p components-gallery -p markdown --lib --bin components-gallery --bin markdown --no-fail-fast -- accessibility command:: label:: form::
cargo test --locked --no-fail-fast -p markdown -p components-gallery -p motion -p canvas-board -p notes -p log-viewer -p todo -p charts -p counter -p multi-window -p clipboard -p tasks -p input-methods
cargo test --locked --features windows -p menus -p tray -p dialogs -p fetch -p live-chat -- accessibility
cargo test --locked -p div-components -p components-gallery --test accessibility_tree --test hidden_content --test disabled_follows_signal --bin components-gallery --no-fail-fast -- the_tree_of_each_component_matches_chromium a_screen_reader_can_work_the_components command the_dropdown_menu_opens_and_chooses the_dropdown_submenu_opens_and_chooses
cargo test --locked -p divui --features windows,testing --lib --test reading_text -- a_notification_is_said_each_time a_screen_reader_is_told_without_a_frame
```

## Verification after the NVDA review

Before repair the headless tests reproduced loss of focus on removal,
changing validation messages, the missing main landmark, an unnamed
palette and the wrong Windows word stop. Moving the palette heading ahead
of the content initially failed the border spacing test. Keeping it after
the content inside the modal passed both that test and the naming test.

The Windows commands below passed 6 editing checks, 41 gallery and
component checks, 59 demo checks and 23 platform and input checks, with
overlap. Linux results for these repairs are pending. The earlier five
Linux groups covered `504f2c79`.

```text
cargo test --locked -p div-engine -p divui -p markdown --lib --bin markdown --test text_control_oracle --test text_entry_oracle --test reading_text --no-fail-fast -- word_navigation control_right_reaches text_controls_match_chromium text_entry_matches_chromium a_page_is_read_by_word text_editing_uses_grapheme_boundaries
cargo test --locked -p div-components -p components-gallery --lib --bin components-gallery --test accessibility_tree --test hidden_content --test reactive_props --test site_page --no-fail-fast -- palette_trigger command form radio_group the_tree_of_each_component_matches_chromium a_screen_reader_can_work_the_components
cargo test --locked --no-fail-fast -p components-gallery -p signup -p settings -p todo -p markdown -p log-viewer
cargo test --locked -p div-platform -p divui --features div-platform/windows,divui/windows,divui/testing --lib --test preedit_cursor --test input_events_app --test native_focus --no-fail-fast -- preedit ime_ composition platform_observer a_screen_reader_is_told the_window_loops_application
```

`python -m unittest discover -s tools/assistive -t .` passed 28 tests on
Windows. The Unix socket test was not run. Replaying the eight transcripts
confirmed the per-scenario counts and that each differing number occurs
exactly once in the table. The workflow YAML, PowerShell files and page
scripts parsed. A simulated page wrapped Tab both ways. The local execution
policy blocked loading the PowerShell helper for a simulated installation.
No live Windows client, browser or reader rerun was performed locally.

## Sources

Original work. The reference controls follow the
[ARIA Authoring Practices patterns](https://www.w3.org/WAI/ARIA/apg/patterns/).
The event checks use [UI Events, Composition Events](https://www.w3.org/TR/uievents/#events-compositionevents)
and [Input Events Level 2, Input Method Editors](https://www.w3.org/TR/input-events-2/#input-method-editors).
The recording service uses the Speech Synthesis Interface Protocol.
The first review uses the paired transcripts, key logs and capability
reports from 52485209963 and the pinned AccessKit dependency sources
identified in the adapter table. No reader source or adapter code was
copied. The input profiles are the Windows Japanese and Simplified Chinese
Microsoft text service identifiers.
