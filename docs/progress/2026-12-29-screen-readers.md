# Screen readers and input methods, 29 December 2026

Run 52485209963 of [Screen readers and input methods](../../.github/workflows/assistive.yml)
started before the repairs below. The Ubuntu job stopped during installation.
The Windows recordings are pending review.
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
- No spoken expectations are approved. Review the first
  recordings against Chrome and the ARIA Authoring Practices before recording
  differences or attributing failures to the drivers, platform or demos.

## Ubuntu package failure

Ubuntu 24.04 had no `ibus-anthy` package. Neither Orca nor IBus ran in
52485209963. The repository offered `ibus-mozc` 2.28.4715.102+dfsg-2.2build7.
The driver now selects `mozc-jp` for Japanese and `libpinyin` for Chinese.
It installs the Mozc engine configuration with `active_on_launch: True`
before starting IBus and saves the engine list in `ibus-engines.txt`.
Each install prints package policy and lists missing candidates. Orca and
IBus install separately so either driver can run if the other install fails.
The second Linux trial is pending review.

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

## Sources

Original work. The reference controls follow the
[ARIA Authoring Practices patterns](https://www.w3.org/WAI/ARIA/apg/patterns/).
The event checks use [UI Events, Composition Events](https://www.w3.org/TR/uievents/#events-compositionevents)
and [Input Events Level 2, Input Method Editors](https://www.w3.org/TR/input-events-2/#input-method-editors).
The recording service uses the Speech Synthesis Interface Protocol.
