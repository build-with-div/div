# Review of the reactive runtime, 24 December 2026

- Text in a `DynChild` no longer subscribes the effect that builds it, so the child is not built again when only its text changes.
- `For`: items with equal keys keep a row each, matched in order. Rows were left behind before.
- `on_error` handlers run like listeners: they subscribe nothing, and what they make belongs to no effect's run.
- `Resource`: a result and the end of `loading` are one change, so a fetch the result starts stays `loading`.
- `set_attribute_ns` and `remove_attribute_ns` without a namespace move an `img`'s picture and size, and refuse the viewport.
- `Node::node_name` is `Element::node_name` for an element.
- `WindowHandle::set_icon` returns an error for an image that cannot be an icon. One in a later `WindowSpec` is reported to the window's document, and the window opens without it. Before `run`, `run` still returns it.
- A document drops a picture with the last `img` that shows it through `src`. `Document::add_image` and `register_image_resource` keep theirs.
- `shell::open_url` and `reveal` open again after the thread's last `HeadlessApp` is dropped.
- `native_control_geometry.rs` runs at scales 2 and 3 on Windows again, with the sizes it had: those at scale 1. No Chromium capture on Windows says whether they are right (gap `windows-control-widths`).

Tests: `divui/tests/runtime_regressions.rs` (all six fail on the sources before), and unit tests in `image.rs`, `shell.rs`, `window.rs`, `app_spec.rs` and `div-dom/src/image_registry.rs`.
