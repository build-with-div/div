//! The examples of the guides and the cookbook (`examples/guides`), which the
//! website shows whole. Run with
//! `cargo test -p divui --features async,http,testing,dialog --test guides`.

#![cfg(feature = "testing")]
// Some examples open windows or dialogs, so they compile and nothing calls them.
#![allow(dead_code)]

// Plain `#[path]` modules, so that rustfmt and the format check reach every example.
#[path = "../../../examples/guides/cookbook/animation_frame.rs"]
mod animation_frame;
#[path = "../../../examples/guides/async_work.rs"]
mod async_work;
#[path = "../../../examples/guides/canvas.rs"]
mod canvas;
#[path = "../../../examples/guides/cookbook/clipboard.rs"]
mod clipboard;
#[path = "../../../examples/guides/cookbook/custom_font.rs"]
mod custom_font;
#[path = "../../../examples/guides/cookbook/dark_mode.rs"]
mod dark_mode;
#[path = "../../../examples/guides/cookbook/debounce.rs"]
mod debounce;
#[path = "../../../examples/guides/dialogs.rs"]
mod dialogs;
#[path = "../../../examples/guides/cookbook/drag.rs"]
mod drag;
#[path = "../../../examples/guides/drag_and_drop.rs"]
mod drag_and_drop;
#[path = "../../../examples/guides/cookbook/drop_files.rs"]
mod drop_files;
#[cfg(feature = "http")]
#[path = "../../../examples/guides/cookbook/fetch.rs"]
mod fetch;
#[path = "../../../examples/guides/cookbook/focus_on_open.rs"]
mod focus_on_open;
#[path = "../../../examples/guides/forms.rs"]
mod forms;
#[path = "../../../examples/guides/cookbook/image_bytes.rs"]
mod image_bytes;
#[path = "../../../examples/guides/lists.rs"]
mod lists;
#[path = "../../../examples/guides/long_list.rs"]
mod long_list;
// `websocket.rs` tests it with a server.
#[cfg(feature = "websocket")]
#[allow(dead_code)]
#[path = "../../../examples/guides/cookbook/live_feed.rs"]
mod live_feed;
#[path = "../../../examples/guides/cookbook/modal.rs"]
mod modal;
#[path = "../../../examples/guides/motion.rs"]
mod motion;
#[path = "../../../examples/guides/notes.rs"]
mod notes;
#[cfg(feature = "desktop")]
#[path = "../../../examples/guides/cookbook/open_link.rs"]
mod open_link;
#[cfg(feature = "desktop")]
#[path = "../../../examples/guides/packaging.rs"]
mod packaging;
#[path = "../../../examples/guides/cookbook/print_to_pdf.rs"]
mod print_to_pdf;
#[path = "../../../examples/guides/cookbook/resize.rs"]
mod resize;
#[cfg(feature = "dialog")]
#[path = "../../../examples/guides/cookbook/save_dialog.rs"]
mod save_dialog;
#[path = "../../../examples/guides/cookbook/save_state.rs"]
mod save_state;
#[path = "../../../examples/guides/cookbook/search.rs"]
mod search;
#[cfg(feature = "desktop")]
#[path = "../../../examples/guides/cookbook/second_window.rs"]
mod second_window;
#[path = "../../../examples/guides/ship_your_app.rs"]
mod ship_your_app;
#[path = "../../../examples/guides/cookbook/shipped_file.rs"]
mod shipped_file;
#[path = "../../../examples/guides/cookbook/shortcuts.rs"]
mod shortcuts;
#[path = "../../../examples/guides/cookbook/snapshot_test.rs"]
mod snapshot_test;
#[path = "../../../examples/guides/state.rs"]
mod state;
#[path = "../../../examples/guides/cookbook/stopwatch.rs"]
mod stopwatch;
#[path = "../../../examples/guides/styling.rs"]
mod styling;
#[path = "../../../examples/guides/svg.rs"]
mod svg;
#[path = "../../../examples/guides/cookbook/tabs.rs"]
mod tabs;
#[path = "../../../examples/guides/theming.rs"]
mod theming;
#[cfg(feature = "desktop")]
#[path = "../../../examples/guides/cookbook/title_bar.rs"]
mod title_bar;
#[path = "../../../examples/guides/cookbook/validated_field.rs"]
mod validated_field;
#[path = "../../../examples/guides/video.rs"]
mod video;
