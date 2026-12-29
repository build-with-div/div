# Screen readers and input methods, 29 December 2026

The first recording is pending. Start [Screen readers and input methods](../../.github/workflows/assistive.yml)
with its defaults. [CI](../CI.md#screen-readers-and-input-methods) describes
the inputs and artifacts.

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
  input script parsed. Bash syntax was not checked locally because the shell
  failed to start.
- No hosted run, live reader, browser or system input method has been tested
  in this round. No spoken expectations are approved. Review the first
  recordings against Chrome and the ARIA Authoring Practices before recording
  differences or attributing failures to the drivers, platform or demos.

## Sources

Original work. The reference controls follow the
[ARIA Authoring Practices patterns](https://www.w3.org/WAI/ARIA/apg/patterns/).
The recording service uses the Speech Synthesis Interface Protocol.
