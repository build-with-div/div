# App services, 24 December 2026

- `view!`: attributes, `class:name`, `prop:`, `style=` and `ref` follow signals. `divui/tests/view_attributes.rs`.
- Run-time styles: `set_style`, custom properties, `css!`. `runtime_style.rs` compares with `app-services-v1/inline-style-linux.json`.
- An attribute that sets a control's default no longer changes a value the user edited (HTML's dirty value flag).
- Window focus: `blur` and `focus` in Chromium's order, `Document::has_focus`. `window_focus.rs` with `window-focus-linux.json`.
- `Image` from bytes, a file, a `data:` URL or the resource provider; `img` takes `width` and `height`. `app_services.rs`.
- Icons: `App::icon`, `WindowSpec::icon`, `WindowHandle::set_icon`; `[package.metadata.div] icon` for `div build`.
- `shell::open_url`, `shell::reveal`, `paths`, `system_time_zone`. The calls into the desktop itself are untested, as is an icon on a real window.
- Captures: `tools/qualification/capture_app_services_oracle.py`, two equal runs of the pinned Chrome.
- Known differences from Chromium are in the two oracle tests, `time_zone.rs` and `forms_activation_oracle.rs`.
