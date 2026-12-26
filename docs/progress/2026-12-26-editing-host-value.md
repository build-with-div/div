# 2026-12-26 — Editing host values

Removed the two closed static-table blockification gaps and compare editable click focus and the `focusable_generics` tree directly with the existing recordings. No recordings or comparison rules changed. Editing hosts now expose rendered text as their accessibility value; committed typing at the page caret updates the value in the incremental tree. Native password values still use the masked control value, and a password nested in a host contributes no text to the host's value.

Evidence: the existing `focusable_generics`, `inputs` and `textarea_value` recordings; HTML’s rendered text collection steps; and two byte-identical runs of each offline Chromium 147.0.7727.50 CDP probe using `capture_accessibility_tree_oracle.py`. Probe input SHA-256 hashes (blocks/typing, whitespace/visibility, nesting/table): `0700a5a85bbb4dc62d4e574b815bfd4680d12b76c5cd1c2dbdc6f7fd4b0ea9f3`, `0f126098f2a4806f3f2fcc16197e9d3d88061241fb7a49582b53594f8f1ee046`, `e6ff6c7db7e6214fd0d48260a9eeb35aed32b3e62915f5b6303f10130a226c5b`.

Verification via `div.py`, with `MODE` = `cargo` (Windows) and `linux` (WSL):

```text
python C:/div-out/swarm/bin/div.py MODE --time-limit 10 closed-gaps test --locked -p divui --features async,http,testing --no-fail-fast --test accessibility_screen_reader --test accessibility_tree_oracle --test blockify_oracle --test editing_host_focus --test editor_oracle --test focus_fixup_oracle --test focus_navigation_oracle --test focus_options --test link_focus --test native_focus --test window_focus --test windows_accessibility --test dialog_wpt --test view_attributes --test contextmenu_oracle --test default_drag_oracle --test form_data_oracle --test forms_activation_oracle --test forms_activation --test keyboard_scroll_oracle --test native_disabled_groups --test native_input_notifications --test text_entry_oracle --test text_control_oracle --test text_control_selection --test text_selection_oracle --test v02_conformance
python C:/div-out/swarm/bin/div.py MODE --time-limit 10 closed-gaps test --locked -p div-engine --no-fail-fast --test accessibility_pages --test accessibility_scroll_ownership --test dialog_accessibility_oracle --test focus_fixup_oracle --test focus_navigation
```

Windows: 196 divui and 23 div-engine passed; 2 existing ignores. Linux: 197 divui and 23 div-engine passed; 1 existing ignore. No failures. `windows_accessibility` ran zero tests with the requested headless features. Windows `check -p divui --features async,http,testing` passed. Before the fix, Windows `blockify_oracle` reported exactly the two closed gaps; after removing the stale AX gap and before repairing the value, `DIV_A11Y_PAGE=focusable_generics` still failed on `"Edit"` versus `""`. `check_rust_format.py` reported 43 diagnostics in unchanged files and none in the edited files.

Not qualified: the probes cover the tested rendered hard breaks, not AX values under complex wrapping or all CSS layouts. Editing still lacks cross-node replacement and rich editing commands (including Enter, paste and IME) in editing hosts; those do not use the committed-text path. Native desktop accessibility, full suites and pixel census were not run here.

## Sources

Original work.
