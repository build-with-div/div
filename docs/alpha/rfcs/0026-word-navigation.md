# 0026 Forward word navigation in Windows apps

## Problem

In the NVDA comparison, Chrome on Windows read the asterisk on the first
Ctrl+Right in “Buy *fresh*”. Div read “Buy”. The control stopped before
the space and the accessibility text run grouped that space with “Buy”.

## Proposal

Let the host select forward word stops with
`Engine::set_windows_word_navigation`. Windows app builders, including
headless apps, enable this when attaching the document. Text controls move
to the start of the next word or punctuation, including when extending a
selection. Keep word deletion separate. Moving in a password still treats
the whole value as one word.

## Affected tracks

Engine implements the movement. Framework selects the host convention.
The Markdown example tests the user-visible key sequence. There is no
change to page selection or rich editing hosts.

## Migration

The default for an engine or document used without an app is unchanged.
Existing app authors need no changes. Embedders driving an engine directly
can choose the Windows behavior explicitly.
