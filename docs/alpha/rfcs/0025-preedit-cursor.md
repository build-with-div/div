# 0025 Input method cursor positions

## Problem

The desktop input method can place the caret inside its preview. Passing
only the string to the editor leaves both the caret and the position sent
back to the input method at the end of that string.

## Proposal

Give `PlatformApplication` a default `preedit(text, cursor)` callback.
For example, `preedit("日本".into(), Some((3, 3)))` places the caret between
the two characters. The endpoints are UTF-8 byte offsets within the preview.
The default implementation delivers the existing text-only event.

For native text controls and editing hosts the engine stores the visible
selection separately from the range the next preview replaces. Painting
and the candidate window use the same selection focus. Commit replaces the
entire preview. Cancellation restores the original text and selection.

## Affected tracks

Framework forwards the cursor through the window wrapper and applies it
during the edit. Engine supplies `update_control_preedit` and
`update_host_preedit`. The components track can give a command search field
the same accessible name as its list through the existing label option.

## Migration

The engine methods and platform default can land together with their
framework callers. Existing text-only composition callers keep their
end-of-preview caret. Custom application wrappers should forward `preedit`
to opt in. The native C event layout stays unchanged.
