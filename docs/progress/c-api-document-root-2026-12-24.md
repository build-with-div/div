# The C API's `html` and `body` (gap `c-api-document-root`), 24 December 2026

Owner: fidelity, with framework (the C API). RFC 0022, section "The C API".

## Change

- `Document::from_shared_engine` builds `html` and `body` through the same
  function as a native document (a second document over one engine keeps
  them) and returns a `Result`. The shared-engine exceptions in `divui`'s
  guards, `Element::parent` and `offset_parent` are removed.
- `divui_document_root` writes `body`; the new `divui_document_element`
  writes `html`. The style preset of C documents stays `NONE`.
- `div-ffi` applies `divui`'s guards in `divui_element_remove`,
  `divui_element_set_text`, `divui_element_remove_all_children` and
  `divui_element_clone_subtree_v1`, refuses `DIVUI_ELEMENT_HTML` and
  `DIVUI_ELEMENT_BODY` in `divui_element_create`, maps scroll calls on
  `html` to the viewport as `divui` does, and returns NULL for `html`'s
  parent.
- Gap `c-api-document-root` is closed. Gap `c-api-document-listeners` is
  new: a listener on the root no longer hears the viewport's `scroll`,
  events that bubble past `html`, or presses below `html`'s box.

## Verification

On Windows through the swarm build kit, on the merge-queue tree (main
`ce05bf5` with #204, #203, #202, #201 and #200):

| Command | Result |
| --- | --- |
| `cargo test --no-fail-fast -p divui -p div-ffi --features "divui/async divui/http divui/testing"` | 666 pass, 0 fail, 10 ignored |
| `python tools/ffi/verify_abi.py --library …/div_ffi.dll --keep-going` | 165 symbols; all 41 C and 35 C++ examples built and ran |
| `python tools/ffi/generate_ffi.py --check` | no drift |
| `python tools/conformance/verify_v02.py` | 73 scenarios, exact test parity |

Not run locally: `hardening.yml`'s Linux jobs, windows-msvc's Win32 runtime
step (it runs `divui`'s Windows-gated tests, which this change does not
touch) and the SDK archive smoke (it builds `hello.c`, which the C ABI run
covers).

Census: not needed. `cargo tree -p pixel-compare -i div-ffi` and `-i divui`
match no package.
