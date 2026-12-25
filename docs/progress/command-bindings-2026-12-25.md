# Command: Ctrl+N, J, P and K (components, 25 December 2026)

- **What changed:** `CommandState` moves the active row with Ctrl+N and Ctrl+J (down) and Ctrl+P and Ctrl+K (up), as the arrows do, like cmdk's `vimBindings`. They are on by default; `CommandOptions::vim_bindings: false` turns them off. Other modifiers held with Ctrl disable them.
- **Supersedes:** the "Not built" entry in `command-primitive-2026-12-25.md`. cmdk's Alt and Meta arrow bindings are still not built.
- **Tests:** two, through the public API: the four bindings, and turning them off.
- **Verification:** `div.py cargo --windows gallery-nav test -p div-components --lib`: 193 passed.
- **Needs census:** no.
