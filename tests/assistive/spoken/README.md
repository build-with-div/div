# Reviewing spoken text

The [manual workflow](../../../docs/CI.md#screen-readers-and-input-methods)
records pairs of transcripts. Keep newly approved files in
`tools/assistive/expected/<reader>/<scenario>.txt`. Files here remain checked
as well. Never promote a run automatically.

1. Check the version, both commits and `problems.txt`. Follow the keys in
   `tools/assistive/steps`. A failed search can put every later key on a
   different control. Resolve those failures before judging the next steps.
2. Listen through the text of both sides. A vertical bar separates phrases.
   `(nothing)` means silence. A missing side means that step ran only on the
   other side. Narrator can lose phrases earlier in the same step.
3. Compare with the [ARIA Authoring Practices](https://www.w3.org/WAI/ARIA/apg/patterns/).
   Prioritize traps, lost focus, unreachable actions and silent errors. Then
   check names, roles, state changes, position and count, live messages and
   text navigation. Judge whether the same information reaches the user.
   Chrome's browse commands can differ from a native reader's commands.
4. Record each confirmed gap and its owner in the dated progress record.
   Explain each reviewed difference beneath the step with a line starting
   with two spaces, an exclamation mark and a space. Retain both actual
   phrases. The next run checks both exactly and preserves notes on unchanged
   steps. Investigate changed speech before replacing a file.
