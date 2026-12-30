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

## First Orca comparison

Run 52490325312 used the same programs and drivers at `1c6a87e6` on
Ubuntu 24.04 under Xvfb, with Orca 46.1-1ubuntu1, at-spi2-core
2.52.0-1build1 and Chrome for Testing 147.0.7727.50. All six programs
ran. The 359 paired steps include silence and keys echoed without the
control's name. The 167 exact matches therefore do not measure usability.
This run predates the NVDA review repairs. No baseline was approved.

As above, A denotes Div, B the demos or pages, C the driver and D the
platform, adapter or reader. Numbers include headings. When the reader
took a key meant for the web page, the resulting drift counts as C.
D is provisional for missing speech when Div supplied the correct tree
but the trial did not capture bus events.

| Scenario | Equal | Differ | A | B | C | D |
| --- | ---: | ---: | --- | --- | --- | --- |
| gallery-choices | 25 | 22 | 1 58 | 28–31 43 45–46 | 23 56–57 | 7–10 18 35–38 49 |
| gallery-dialogs | 27 | 18 | 1 | — | 16 23 26 28–29 31–32 36–37 39–41 | 9–10 18 20 22 |
| gallery-menus | 25 | 20 | 1 | 9 11 33 | 12–14 16–17 19–23 27–28 47 49–50 | 8 |
| log-viewer | 4 | 19 | 1 | — | 11–15 18 20–23 25–26 | 3–5 8–10 |
| markdown | 38 | 30 | 1 | 29–30 32 37 43–47 57 67 | 53 59–64 69–71 | 4 25 28 33–34 56 66 72 |
| settings | 17 | 25 | 1 | — | 4–7 16–20 25–29 31–33 37 39 43–44 | 3 9 42 |
| signup | 16 | 38 | 1 | 43 45 50 56 | 21–22 25–28 30 41–42 44 46 48–49 51–55 57 60 | 3 7–9 16–18 20 24 34 36 38–39 |
| todo | 15 | 20 | 1 31–32 | 27 | 16–18 24–25 29 33–37 39–40 | 3–4 12 |
| Total | 167 | 192 | 11 | 26 | 106 | 49 |

### What went wrong

1. **Window identification.** All eight openings were just “frame.”
   The two Todo review commands and gallery window review also lacked
   titles. Div gave the title to the window manager but left the AccessKit
   Window unnamed. The desktop adapter now supplies the native title on
   initial presentation, root replacement and rename, preserving explicit
   names. The regression test first saw no label for Log viewer.
2. **Lost speech after Escape.** Orca announced Name, Username, Cancel,
   Save changes, Close and the return to Name. At gallery-dialogs 18 it
   stopped reporting controls. The key log still contains Tab and Shift
   echoes. The Cancel search exhausted six presses, followed by four
   failed 60-press searches. Chrome also entered its infobar. In two
   headless open/close cycles Div sent focus into Name, on to another
   control, then back to the restored Edit profile button. The trial
   cannot establish where the native notifications stopped.
3. **First Tab and combo boxes.** Only the key echoed at Log Viewer,
   Settings, Signup and Todo 3. In Log Viewer, Shift+Tab later announced
   the same Filter lines field. A headless check confirms the very first
   Tab changes TreeUpdate.focus from the root to Filter lines. The next
   target has ComboBox role and DEBUG value. In U 490–491 and 577–578
   the Value interface is numeric. U does not expose the popup kind,
   expanded state or a textual selection through that interface. The
   gallery's four reachable theme selectors were all announced as just
   “combo box.” All five lacked a label. The gallery now supplies Theme
   separately from the placeholder and selection. Its placeholder-only
   example remains covered by the pinned Chrome comparison.
4. **Form and keyboard comparisons.** On Chrome, letters went to document
   navigation during Signup, Settings, Todo and Log Viewer. Arrow keys
   also traversed menu separators and page content. The driver now asks
   Orca for sticky focus mode on those pages and the gallery. Markdown
   already entered focus mode in its editor. The reference pages cycle
   Tab, and only known browser banner phrases are removed. The previous
   review corrected the mismatched sliders, toasts, radio option, Signup
   messages and Todo focus. The Markdown question and task boxes had
   no accessible names. Their tests failed before the new links to the
   dialog heading and description and the labels from task text. The
   reference textarea is wider to keep the shopping line together.
5. **List and switch speech.** Both lists are static, focusable lists with
   no active row or arrow selection. Chrome's Down and Up read lines as
   a document. Div's object review read rows 1 and 2. Both sides reported
   six items at focus. Follow reached AccessKit as Switch with Toggled.
   U 115 and 369–372 produce ToggleButton and Pressed. The invalid state
   is also absent as detailed above. Neither is encoded into a name.

### Which events reached the reader

Div forwards native window events through `div-platform/src/desktop.rs`
and passes the tree and focus separately from the window's active state.
In `accesskit_atspi_common 0.20.0/src/adapter.rs:324–345,541–565`, focus
changes emit Focused on the new and old nodes. Activation emits a window
event and Active on the frame, and ActiveDescendantChanged on the
application pointing at the frame. That is not a list-row event. There
is no corresponding active-descendant notification for an arbitrary
widget in this adapter. U 599 treats focus separately from node changes.
A stable name need not produce a name change on focus.

The exception about an Accessible object came from Orca's own debug
stream. The Div driver uses the speech socket and does not index an
Accessible object. The old summary deduplicated errors across both sides.
It cannot identify the triggering application or prove a connection to
the silence. The next run records exception summaries per side and
observes AT-SPI activation, focus, accessible names and active descendants
independently. Compare source process, path, role and name against key
times before assigning the unresolved silences to a particular layer.

### IBus setup failure

IBus 1.5.29-2 listed Mozc 2.28.4715.102+dfsg-2.2build7 and libpinyin
1.15.7-1build2. All six engine requests returned 1 after the correct
Div control gained focus. No composition keys were sent. Preedit,
candidate placement, cancellation and commit were **not run**.

The new probe records verbose daemon output, CLI status, stdout, stderr,
actual selected engine and engine process IDs. It tries both before
opening a window, repeats inside a plain GTK 3 entry immediately and
after two seconds, then cycles from the US engine by Ctrl+Space. GTK
logs preedit and committed changes. The Div checks still require the
requested engine and the original composition assertions. A separate
bounded launch checks unobserved engine processes after all trials so
that it cannot make the earlier trials succeed.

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
overlap. On Linux `fd82c42a` passed all four groups with 5, 41, 58
and 21 tests respectively, replacing the Windows features with Linux.
The earlier five Linux groups covered `504f2c79`.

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

## Verification after the Orca review

The Windows checks below passed 6 focused tests, 20 component and
framework tests and 52 demo tests, with overlap. The exact component
comparison initially failed when the label changed the bare select
example. The gallery now passes the field name as an argument. The
original Chrome cases, expectations and comparison are unchanged.
All four missing names were reproduced before repair. The complete
platform library run passed 84, ignored one and failed two outside
accessibility. The clipboard rejected the write and the loopback command
in the shell handoff test exited with 1. Neither test was retried.

```text
cargo test --locked -p div-platform -p components-gallery -p markdown -p log-viewer --features windows --lib --bins --no-fail-fast -- window_name orca_
cargo test --locked -p div-components -p divui --features divui/windows,divui/testing --lib --test accessibility_tree --test native_focus --no-fail-fast -- select:: accessibility the_tree_of_each_component_matches_chromium a_screen_reader
cargo test --locked -p components-gallery -p markdown -p log-viewer --features windows --no-fail-fast
cargo test --locked -p div-platform --features windows --lib --no-fail-fast
```

On Linux, `bd1e764e` passed the first three commands above with `linux`
in place of `windows` in the features. The six focused checks covered
window names, the first Tab in Log Viewer, gallery focus restoration
and select names, and Markdown task and dialog names. All 20 component
and framework checks passed, including the recorded Chrome tree
comparison. The demo run passed 51 tests. These groups overlap. The
Windows-only Ctrl+Right check accounts for the extra Markdown test on
Windows. The full platform library suite was not run on Linux.

`python -m unittest discover -s tools/assistive -t .` passed 33 tests on
Windows. The Unix socket check was not run. Replaying all eight files
verified that every differing entry occurs once in the Orca table. The
workflow YAML parsed. The revised Bash driver, native AT-SPI capture,
GTK and IBus probes and the reader rerun still need hosted verification.
Reusing the programs from 52490325312 tests the diagnostics against
`1c6a87e6`. Verifying the new names with Orca requires a fresh build.

## Third hosted trial

Run 52502558986 built and drove `e5e814e5`. The programs and drivers
matched on all three hosts. No reader baseline has been approved.

### NVDA on Windows Server 2025

NVDA 2026.3.3 compared six demos with Chrome for Testing 147.0.7727.50.
The Windows job passed. The prior Windows artifacts are from 52485209963
(`0852b173`). Run 52490325312 contains only Linux results. The new job
reported the same audio initialization error and one missed Chrome search.

Each row compares paired actions in order, excluding headings and
one-sided commands. Log Viewer 3 changed from Tab to a Tab search for
Filter lines. The numbers in the last three columns are **new** transcript
entry numbers, including headings. The other 140 paired steps matched
on both runs. Equal speech includes equal silence. A change of comparison
can reflect a different Chrome response or restored alignment.

| Scenario | Equal before | Equal now | Now equal | Newly different | Different in both |
| --- | ---: | ---: | --- | --- | --- |
| gallery-choices | 16 | 22 | 23 29–31 46 58 | — | 1 6–8 13–14 18 21–22 27–28 34–38 41–43 45 48–50 55–56 |
| gallery-dialogs | 19 | 28 | 12 17 32 36 41–44 48 | — | 1 7 9–10 16 18 20 23 27–29 33 37–39 46 50 |
| gallery-menus | 15 | 21 | 11 22 27 36–37 42 | — | 1 7–9 13–14 17 19–21 23 25 28 32–34 38 40 43 47–51 |
| log-viewer | 7 | 3 | — | 8–10 18 | 1 3–6 11–16 19 21–22 24 26–27 |
| markdown | 31 | 40 | 28 30 32–33 38 58–64 | 57 67 72 | 1 4–25 29 34 |
| settings | 15 | 22 | 23 26 28–29 37 42 44 | — | 1 3–7 9 24–25 27 31–34 38–41 43 45 |
| signup | 25 | 25 | — | — | 1 3–4 7 9 16–18 24–25 28–29 31 34 36–39 42–46 48 50–52 56–57 |
| todo | 20 | 22 | 27 29 33 | 32 | 1 3–4 17–18 34–40 |
| Total | 148 | 183 | 43 | 8 | 169 |

- **Forms and focus.** Name and Username were read with their values.
  The dialog opener regained focus. Both sides announced “2 items left”
  and “Remove Ship to production, button” after deletion. The placeholder
  returned after adding an item. Signup no longer read out every email
  prefix or password length. At 43 the email hint was still heard twice,
  including the changed description. Invalid entry was still missing.
- **Gallery.** Comfortable moved to Default, 1 of 3. The sliders began at
  20 and 70. The command palette had a title and description and matching
  navigation and Billing results. The Theme select had a name, three
  options and correct positions. The check and radio menu roles, expanded
  announcements, landmarks and current item still differed. Both Div
  toasts spoke, while Chrome was silent at 43 and 45.
- **Markdown.** NVDA read the Escape hint, toggle states, Bread and Cheese
  names and save question. Ctrl+Right spoke “star” on both sides. The
  Chrome walk started with Open and missed New at 4, so the toolbar steps
  through 25 cannot establish paired parity. The driver now steps back
  before that search. Chrome also said “multi line” and list sizes.
- **Settings and Log Viewer.** Both tab searches reached the right tabs.
  Panels still lacked “property page.” Chrome's reference had two accent
  choices instead of four, an empty port instead of 8080 and different
  required text. Those reference values have been aligned for the next
  trial. The log filter, DEBUG and INFO were reached. Chrome read rows
  on Down and Up while Div was silent. Switches still sounded like
  pressed or unpressed toggle buttons and combo boxes lacked “opens list.”

### Orca and AT-SPI

Orca 46.1 on Ubuntu 24.04 matched Chrome at 216 of 359 paired steps.
It spoke the window titles, Theme, Bread and the Markdown question.
The first Tab in Log Viewer produced only “tab.” The independent
AT-SPI observer received focus on Filter lines about 7 ms after the key.
The search reached the announced name on a later pass. After the first
Escape in gallery-dialogs the bus recorded 251 positive focus events
from the demo, starting with Edit profile, Name, Username and Cancel.
Orca echoed keys without announcing those controls. Focus delivery to
the bus is confirmed. The cause of the subsequent silence is unresolved.
The Accessible TypeError was logged on the Chrome side of Settings and
gallery-dialogs. It was not reported on the Div side.

### Input trials

GTK 3 received preedit and committed 日本 and 你好 under IBus 1.5.29-2,
Mozc 2.28.4715.102+dfsg-2.2build7 and libpinyin 1.15.7-1build2.
Engine selection returned 1 but independent readback showed the requested
engine. The Div event logs showed the following final **values** per
stage. Only the Chinese editable element's candidate selection included
a matching nonempty compositionend. None of the six passed all checks.

| Language and control | First preview | After Escape | After choice | After Enter |
| --- | --- | --- | --- | --- |
| Japanese input | にほん | にほん | にほん | にほん |
| Japanese textarea | にほん | にほん | 日本 | にほん |
| Japanese editable | nいほん | nいほん | nにほん | にほん |
| Chinese input | 你好 | 你好 | 你好 | nihao |
| Chinese textarea | 你好 | 你好 | 你好 | nihao |
| Chinese editable | n | n | 你好 | nihao |

In five trials Ctrl+A after Escape committed U+0001. Later edits often
arrived as plain insertText. Both editable trials leaked an initial n.
This rules out a complete lack of preedit support or a failure of the
driver to reach either engine. It does not locate the missing native
callback inside XIM. Popup coordinates changed with the field. The
24-bit window captures failed, so underline and exact placement remain
unverified.

For IBus sessions the new Linux path requests a D-Bus input context,
forwards key press and release, reports focus and physical caret
coordinates, and processes preedit visibility and commits in signal
order. Password fields are excluded. Winit XIM remains the fallback.
The platform now rejects single shortcut control bytes as text. The
hosted probe supplies the daemon address, traces the selected backend
and uses the same one-Space Japanese conversion as GTK. The picture
decoder handles padded 24-bit and 32-bit pixels and planar TrueColor.

On Windows 11 ARM build 26200 the direct Narrator launch failed with
WinError 740. Both Basic language capabilities changed to Installed
without a restart. The user lists lacked the requested languages.
Neither Narrator speech nor Windows composition was tested. The next
trial uses Windows' Ctrl+Windows+Enter shortcut, verifies the process
and tries the Microsoft profiles on x64 Server 2025, adding each profile
before applying the language list. The client host remains selectable.

### Verification of the third-trial changes

The Ctrl+A replay failed before filtering the control byte. On Windows
the first command passed 26 checks including all four preedit cursor
tests and the recorded text entry oracle. The input demo test also
passed.

On Linux, `d3231cc24` passed 26 checks and the input demo test with
the same commands, replacing `windows` with `linux` in the feature names.
The Linux checks included a local D-Bus peer that sent a preedit signal
before replying to a key event. A separate test confirmed that hiding
the preview immediately before committing it produces one edit.
The four preedit cursor tests and the recorded Chrome text entry
comparison passed. The demo test injected composition into all three
controls. These checks used no running input method. Real cancellation,
repeat composition and candidate placement still require a fresh hosted
build with Mozc and libpinyin.

```text
cargo test --locked -p div-platform -p divui -p div-engine --features div-platform/windows,divui/windows,divui/testing --lib --test preedit_cursor --test input_events_app --test native_focus --test text_entry_oracle --no-fail-fast -- ibus_ preedit ime_ composition text_entry_matches_chromium
cargo test --locked -p input-methods --features windows
```

`python -m unittest discover -s tools/assistive -t .` passed 36 tests on
Windows. The Unix socket test was not run. Synthetic XWD tests covered
both byte orders, row padding, short data and plane order. The Narrator
test used a simulated process list and keyboard.

## Desktop IBus discovery and editor lifetime

This section records the intermediate client at `4ce2481cb`. The fourth
trial ran an earlier build. Its results below led to removal of the
private bus and address file routes before the next hosted trial.

For X11 with `XMODIFIERS=@im=ibus`, Div tries `IBUS_ADDRESS` first.
It asks the session bus for the machine ID with
`org.freedesktop.DBus.Peer.GetMachineId`. It looks up just the display's
address file in `$XDG_CONFIG_HOME/ibus/bus` or `~/.config/ibus/bus`.
For example, `:99.0` selects `<machine-id>-unix-99`. The file must be a
small regular file owned by the user with a local socket address and a
positive daemon PID that passes signal zero. Missing or damaged files
fall through to the IBus portal on the session bus. Without a session
bus, automatic discovery is unavailable. Winit remains the fallback.

Each editor has a private connection on a worker. Direct attempts get
two seconds each and portal activation gets five, within nine seconds
overall. Winit keeps keys until the worker is ready and any XIM preview
finishes. A key then has one 500 ms deadline for the complete exchange.
The worker batches signals through the matching reply. A timeout drops
the receiver before forwarding the original event. A new focus may
retry after a two-second delay following failure.

The popup's owner receives keyboard input. Div tracks the document,
node and generation across those events. Switching editors or closing
a window retires the old worker, including an incomplete handshake.
Applications implementing `PlatformApplication` directly with multiple
editors should supply a stable `text_input_id` per editor. The default
assumes one editor. Password fields have no direct input context.

Winit 0.30.13 exposes Shift, Control, Alt and Super in `ModifiersState`.
Div reads X11 Lock and Mod2 on the first relevant key and refreshes them
on Caps Lock and Num Lock. These bits let an engine distinguish letter
case and keypad modes. Whether the two tested engines depend on either
bit is unmeasured. Winit's XKB state produces the key event before Div
asks IBus. The synthetic dead-key and Compose test checks that an
unconsumed event retains that text. A real `xkb:de::ger` layout was
not run. It requires an X server and a running input method.

### Verification before the fifth trial

Two windows initially returned the same editor ID in the new headless
test. After the repair the first Windows command passed 33 checks,
including the popup field, password exclusion, address parser, lock
mask, retry interval and existing preedit and Chrome entry tests.
The second passed three checks including the three-editor demo.

```text
cargo test --locked -p div-platform -p divui -p div-engine --features div-platform/windows,divui/windows,divui/testing --lib --test ibus_target --test preedit_cursor --test input_events_app --test native_focus --test text_entry_oracle --no-fail-fast -- ibus_ preedit ime_ composition text_entry_matches_chromium the_window_loops_application_passes_on_every_method
cargo test --locked -p divui -p input-methods --features divui/windows,divui/testing,input-methods/windows --lib --bin input-methods --no-fail-fast -- the_window_loops_application_passes_on_every_method composition
cargo test --locked -p div-platform -p divui --features div-platform/windows,divui/windows,divui/testing --lib --no-fail-fast
python -m unittest discover -s tools/assistive -t .
```

The third command exited 101. The divui library passed 247 tests with
one ignored. The platform library passed 91 with one ignored and two
failures. In `windows_clipboard.rs:270` the clipboard refused the data.
In `shell.rs:382` the loopback ping returned exit code 1. Neither test
uses the input client. The Python suite passed 38 checks and skipped
one Unix-only check.

On Linux at `4ce2481cb`, the first command above with `linux` in place of
`windows` in both feature names passed 37 checks. The separate command
`cargo test --locked -p input-methods --features linux` passed its one
test, which injected composition into all three editors. Neither run
used a live input method.

On private Unix socket pairs a D-Bus peer delayed a commit by 35 ms.
Div delivered the preview first, then the commit. The next key carried
Lock and Mod2 (`0x12`) and retained its original `é` when unconsumed.
In the timeout test the peer sent a commit but withheld the reply past
500 ms. The resulting text was exactly `ab`, with each key delivered
once and the pending commit discarded. Closing one simulated editor
retired its connection while the other window and popup each received
only their own edits. A separate test cancelled a worker during opening.
The retry test simulated focus changes and elapsed time. A live
`ibus restart` remains untested.

## Fourth hosted trial

Run 52518930280 used `c018a1fd` for programs and drivers on both hosts.
The Windows 11 Narrator result was still outstanding during this review.

### Chinese input on Windows Server 2025

Microsoft Pinyin (0804, image build 26100) passed the event checks in
the Name input. This is the first real Windows input pass. In
`ime/zh-CN/name`, `preview.png` shows underlined `ni'hao`. The demo
started at (52, 52). The candidate window in `positions.json` started at
(135, 167), just below the end of that text. It disappeared after
selection. The screenshot does not include its contents. Escape ended
the composition with an empty value. Space chose 你好. Enter committed
`nihao` without submitting. Notes also recorded a 你好 commit but stopped
during reset. It has no completed result. Message was not run.

The limiting step was Windows servicing. In `windows.log` the Japanese
step began at 12:39:42 UTC. At 12:39:50 `Language.Basic~~~ja-JP~0.0.1.0`
was offered and NotPresent. The 15-minute limit expired before
`Add-WindowsCapability` returned a result. There is no after snapshot,
profile verification or Japanese typing evidence. Chinese Basic went
from NotPresent at 12:54:58 to Installed at 13:09:15, including the
capability queries. Its profile was listed under `zh-Hans-CN`. The
Name result took 12 seconds after layout verification. Notes started
at 13:09:46 and the job cut it off at 13:09:55.

The supervisor now budgets six minutes per language with a 340-second
internal deadline. Installation gets 165 seconds. The after snapshot,
profile selection and each field have separate deadlines and result
files. The profile check matches the input tip across tag aliases.
If servicing takes as long again, the trial will record a setup timeout
and still attempt the fields. Completion of installation is not assured.

### Ubuntu 24.04 input

GTK committed 日本 and 你好 with IBus 1.5.29-2, Mozc
2.28.4715.102+dfsg-2.2build7 and libpinyin 1.15.7-1build2.
All six Div logs show the private context opening, a zbus invalid
unique-name panic at `message/fields.rs:242` and fallback to winit.
Both worker and executor reported the panic in Japanese Name and Notes.
The earlier peer used a unique sender. A private-bus well-known sender
does not meet the typed header's requirement. The job log also confirms
successful activation of `org.freedesktop.portal.IBus` at 12:34:01 UTC.
`packages.txt` recorded versions only. It did not list service files.

In `ja-JP/name/events.jsonl`, preview updates had the composing flag.
The empty update removed にほん before the removal's `beforeinput`.
After cancellation, 日本 arrived as plain `insertText` without another
preview. In `zh-CN/message/events.jsonl`, the first n was plain text.
Subsequent editable-host start and update events reported false, while
their input events reported true. A synthetic clear deleted 你好 just
before the final 你好 update and commit. The Windows recording also
showed a synthetic clear before commit and two clears on Escape.

Div now coalesces these clears within the native event batch on X11
and Windows. A clear without a commit ends the edit. A text field
reports removal before the value changes, then input and composition
end. In `text-entry-v1` both `max_compose_cancel_text` and
`max_compose_cancel_textarea` now match Chrome 147 and were removed
from the exception list. Four differences remain in 307 scenarios,
including the selection after undo of a cancelled edit. Editable hosts
now set Div's composition flag during start and update while retaining
the cancelability recorded in `editing-host-keys-v1`. A plain XIM
commit with no preview still arrives as text. Div cannot recover
previews the backend never delivered.

### Portal connection for the next trial

The client now uses only the session bus, with the executor driven
inside the worker's error boundary. It checks the sender before typed
header access. A failed exchange discards the private connection and
its pending edits, preserving the 500 ms key deadline and winit fallback.
The address reader and the platform crate's direct libc dependency are
gone. No zbus changes were made.

The client requests `CreateInputContext` on `/org/freedesktop/IBus`,
interface `org.freedesktop.IBus.Portal`. It uses
`org.freedesktop.IBus.InputContext` on the returned object,
`SetCapabilities(9)` for preview and focus, then explicit `FocusIn`.
It leaves `ClientCommitPreedit` at the service default. Div handles
focus changes and closes the owning session connection when retiring
an editor. The fourth run contains no introspection output. The new
runner probe records the public interfaces and property access,
checks focus calls and tries `org.freedesktop.IBus.Service.Destroy`
when advertised. The installed portal's exact property, focus and
cleanup behavior still needs verification.

All seven Div launches, including the repeated Japanese Name field,
remove `IBUS_ADDRESS`. Check the service path in `packages.txt`, owner
and PID in `ibus-portal.txt`, and each field's `route.txt`. Only
`portal` passes the route check. A route alone proves no typing.

### NVDA on Settings and Markdown

NVDA 2026.3.3 and Chrome for Testing 147.0.7727.50, compared with
52502558986. The paired titles matched in order. The table uses
transcript entry numbers including headings and counts equal silence.

| Demo | Paired | Equal before | Equal now | Now equal | Newly different | Different in both |
| --- | ---: | ---: | ---: | --- | --- | --- |
| Settings | 42 | 22 | 23 | 33 43 | 16 | 1 3–7 9 24–25 27 31–32 34 38–41 45 |
| Markdown | 68 | 40 | 61 | 4–24 | — | 1 25 29 34 57 67 72 |
| Total | 110 | 62 | 84 | 23 | 1 | 26 |

Div's Markdown speech was unchanged. Chrome reached New and the toolbar
aligned. The remaining differences concern opening speech, multi-line
and list announcements, and extra Chrome speech entering and leaving
the dialog. Settings 33 (Blue) and 43 (Address) aligned on the Chrome
side. Only Div step 16 changed, adding “English (not supported)” before
Ada. The audio initialization error remained in `problems.txt`.
The proxy switch at 40–41 was still a toggle button with pressed state.
At 45 both readers' transcripts included the required-field message.
Only Chrome also said “invalid entry”.

### Form states and adapter limits

The new headless check found that a native failed check without
`aria-invalid` left the accessibility tree unchanged. Div now marks
the control before sending `invalid`, independently of CSS user
validity. Correction, disabling and form reset are covered. Explicit
ARIA state and the switch role and toggled value already reached
AccessKit in the demos.

- AccessKit 0.25.0 `src/lib.rs:2457` carries Invalid. In
  `accesskit_windows 0.35.0/src/node.rs:437–565,1306–1334` neither
  AriaProperties nor the UIA property table consumes it. An upstream
  change could map the absence of Invalid to true and an invalid field
  to false for `UIA_IsDataValidForFormPropertyId`, include the invalid
  token in AriaProperties and raise changes on correction.
- The hidden-window UIA test confirms Button, AriaRole switch and Toggle
  On changing to Off. The adapter mappings are at 102, 370 and 576–587.
  LocalizedControlType at 267–271 uses only the authored role description.
  AccessKit documents that override for custom control types
  (`src/lib.rs:2162–2168`). There is no independent localized standard
  switch type to send. An upstream adapter could supply a localized
  switch type for Role::Switch when the author supplied no override,
  retaining Toggle and AriaRole. NVDA's state wording would still need
  a new recording. No names, descriptions or adapter sources were changed.

### Fourth-trial verification

The new checks first reproduced the stale invalid state, false
composition flag, extra empty preview and late removal notification.
On Windows the focused command passed 61 tests, the integration command
43, the UIA test one and the demo command 33. The groups overlap.
The Python suite passed 42 tests with one Unix-only skip. Both PowerShell
scripts and the workflow YAML parsed.

On Linux at `8291ee466`, the first, second and fourth commands below
with `linux` replacing `windows` in the feature names passed 67, 43 and
32 tests respectively. All three exited zero. The integration group
left one pre-existing timing measurement ignored. These groups overlap.

The local D-Bus peer sent a signal with a non-unique sender followed
by a successful key reply. Div retired the context and returned the
original key to the caller. The separate timeout, signal ordering,
editor isolation and shutdown tests also passed. The Linux checks
covered the synthetic XIM clear, composition flags, cancellation order,
failed validation, switch state and the pinned Chrome comparisons.
The demo test injected composition in all three editors. The live
IBus portal and the revised Windows time limits still need a hosted run.

```text
cargo test --locked -p div-platform -p divui -p div-engine --features div-platform/windows,divui/windows,divui/testing --lib --test input_feedback --test ibus_target --test preedit_cursor --test input_events_app --test native_focus --test text_entry_oracle --test editing_host_keys_oracle --test forms_activation_oracle --test form_data_oracle --test accessibility_tree_oracle --test accessibility_screen_reader --no-fail-fast -- ibus_ preedit ime_ composition failed_validation_reaches text_entry_matches_chromium editing_host_keys_match_chromium the_window_loops_application_passes_on_every_method matches_chromium invalid match_chromium a_control_is_read_out_once changes_are_announced switch_state_reaches
cargo test --locked -p divui --features windows,testing --test forms_activation --test accessibility_tree_oracle --test accessibility_screen_reader --test input_feedback --test preedit_cursor --test text_entry_oracle --test input_events_app --test native_focus --no-fail-fast
cargo test --locked -p divui --features windows,testing --test windows_accessibility
cargo test --locked -p input-methods -p settings -p signup -p markdown --features windows --no-fail-fast
python -m unittest discover -s tools/assistive -t .
```

## Sources

Original work. The reference controls follow the
[ARIA Authoring Practices patterns](https://www.w3.org/WAI/ARIA/apg/patterns/).
The event checks use [UI Events, Composition Events](https://www.w3.org/TR/uievents/#events-compositionevents)
and [Input Events Level 2, Input Method Editors](https://www.w3.org/TR/input-events-2/#input-method-editors).
The recording service uses the Speech Synthesis Interface Protocol.
The reviews use the paired transcripts, key logs and capability
reports from 52485209963, 52490325312 and 52502558986, the last run's
AT-SPI and composition logs and the pinned AccessKit dependency sources
identified in the adapter table. No reader source or adapter code was
copied. The input profiles are the Windows Japanese and Simplified Chinese
Microsoft text service identifiers.
The Linux client uses the IBus InputContext D-Bus protocol and the
existing zbus dependency. The XIM investigation used winit 0.30.13's
X11 event handling and context interfaces. The window decoder uses the
X Window Dump version 7 format. No reader or input method source was used.
The fourth review used run 52518930280, its two job logs, event logs,
window positions and screenshots, the locked adapter versions above
and the D-Bus header and introspection interfaces. The state mask uses
X11 core modifier bits. The Linux worker uses async-channel 2.5.0,
async-io 2.6.0 and futures-lite 2.6.1 from the desktop dependency graph.
No package version changed.
