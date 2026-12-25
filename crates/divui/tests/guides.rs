//! The examples of the guides and the cookbook (`examples/guides`), which the
//! website shows whole. Run with
//! `cargo test -p divui --features async,http,testing,dialog --test guides`.

#![cfg(feature = "testing")]
// Some examples open windows or dialogs, so they compile and nothing calls them.
#![allow(dead_code)]

macro_rules! examples {
    ($($(#[$attr:meta])* $name:ident = $path:literal,)*) => {
        $(
            $(#[$attr])*
            #[path = $path]
            mod $name;
        )*
    };
}

examples! {
    styling = "../../../examples/guides/styling.rs",
    state = "../../../examples/guides/state.rs",
    forms = "../../../examples/guides/forms.rs",
    lists = "../../../examples/guides/lists.rs",
    notes = "../../../examples/guides/notes.rs",
    async_work = "../../../examples/guides/async_work.rs",
    canvas = "../../../examples/guides/canvas.rs",
    svg = "../../../examples/guides/svg.rs",
    dialogs = "../../../examples/guides/dialogs.rs",
    theming = "../../../examples/guides/theming.rs",
    #[cfg(feature = "desktop")]
    packaging = "../../../examples/guides/packaging.rs",
    validated_field = "../../../examples/guides/cookbook/validated_field.rs",
    #[cfg(feature = "http")]
    fetch = "../../../examples/guides/cookbook/fetch.rs",
    modal = "../../../examples/guides/cookbook/modal.rs",
    dark_mode = "../../../examples/guides/cookbook/dark_mode.rs",
    shortcuts = "../../../examples/guides/cookbook/shortcuts.rs",
    drag = "../../../examples/guides/cookbook/drag.rs",
    custom_font = "../../../examples/guides/cookbook/custom_font.rs",
    #[cfg(feature = "desktop")]
    second_window = "../../../examples/guides/cookbook/second_window.rs",
    #[cfg(feature = "dialog")]
    save_dialog = "../../../examples/guides/cookbook/save_dialog.rs",
    snapshot_test = "../../../examples/guides/cookbook/snapshot_test.rs",
    tabs = "../../../examples/guides/cookbook/tabs.rs",
    search = "../../../examples/guides/cookbook/search.rs",
    debounce = "../../../examples/guides/cookbook/debounce.rs",
    stopwatch = "../../../examples/guides/cookbook/stopwatch.rs",
    clipboard = "../../../examples/guides/cookbook/clipboard.rs",
    animation_frame = "../../../examples/guides/cookbook/animation_frame.rs",
    resize = "../../../examples/guides/cookbook/resize.rs",
    focus_on_open = "../../../examples/guides/cookbook/focus_on_open.rs",
    save_state = "../../../examples/guides/cookbook/save_state.rs",
    image_bytes = "../../../examples/guides/cookbook/image_bytes.rs",
    open_link = "../../../examples/guides/cookbook/open_link.rs",
}
