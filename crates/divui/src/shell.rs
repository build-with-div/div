//! Hand a link to the user's browser, or a file to the file manager.
//!
//! ```no_run
//! div::shell::open_url("https://div.build")?;
//! div::shell::reveal("notes.json")?;
//! # Ok::<(), div::Error>(())
//! ```
//!
//! While a thread has a [`HeadlessApp`](crate::HeadlessApp) nothing opens:
//! [`HeadlessApp::take_opened`](crate::HeadlessApp::take_opened) says what
//! would have.

use crate::style::Error;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Something handed to the user's desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// [`open_url`], with the link as the system gets it.
    Url(String),
    /// [`reveal`].
    File(PathBuf),
}

struct Kept {
    /// The [`Keep`]s of this thread.
    keepers: usize,
    opened: Vec<Opened>,
}

thread_local! {
    /// What a headless app would have opened.
    static KEPT: RefCell<Kept> = const {
        RefCell::new(Kept {
            keepers: 0,
            opened: Vec::new(),
        })
    };
}

/// While a thread has one of these, it keeps what it opens instead of opening
/// it.
pub(crate) struct Keep(());

impl Keep {
    pub(crate) fn new() -> Self {
        KEPT.with_borrow_mut(|kept| kept.keepers += 1);
        Self(())
    }
}

impl Drop for Keep {
    fn drop(&mut self) {
        // An app in a thread local can go after this one.
        let last = KEPT.try_with(|kept| {
            let mut kept = kept.borrow_mut();
            kept.keepers -= 1;
            if kept.keepers == 0 {
                kept.opened.clear();
            }
            kept.keepers == 0
        });
        if last == Ok(true) {
            #[cfg(feature = "dialog")]
            crate::dialog::forget_headless();
            // Outside the borrow: these drop listeners and run the app's
            // effects, and what they own may ask here again.
            #[cfg(all(
                feature = "notification",
                any(target_os = "linux", target_os = "windows")
            ))]
            crate::notification::forget_headless();
            #[cfg(all(feature = "tray", any(target_os = "linux", target_os = "windows")))]
            crate::tray::forget_headless();
        }
    }
}

pub(crate) fn take_kept() -> Vec<Opened> {
    KEPT.with_borrow_mut(|kept| std::mem::take(&mut kept.opened))
}

/// Whether this thread keeps `opened`, and does not open it.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows"),
    all(any(feature = "linux", feature = "windows"), target_os = "macos")
))]
fn kept(opened: Opened) -> bool {
    KEPT.with_borrow_mut(|kept| {
        let keep = kept.keepers > 0;
        if keep {
            kept.opened.push(opened);
        }
        keep
    })
}

/// Whether this thread opens nothing: a headless app runs on it.
#[cfg(all(any(feature = "dialog", feature = "notification"), feature = "async"))]
pub(crate) fn keeps_opened() -> bool {
    KEPT.with_borrow(|kept| kept.keepers > 0)
}

/// Open a link in the user's browser, or a `mailto:` link in the mail
/// program. Returns once the system has taken it.
///
/// Only `http`, `https` and `mailto` links open; anything else, such as a
/// file or a program, is an error. The link never reaches a command
/// interpreter.
pub fn open_url(url: &str) -> Result<(), Error> {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    ))]
    {
        let checked = div_platform::shell::checked_url(url).map_err(Error::Platform)?;
        if kept(Opened::Url(checked)) {
            return Ok(());
        }
        div_platform::shell::open_url(url).map_err(Error::Platform)
    }
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    )))]
    {
        let _ = url;
        Err(Error::PlatformUnavailable)
    }
}

/// Show a file or folder in the file manager, selected in its folder. It
/// must exist.
pub fn reveal(path: impl AsRef<Path>) -> Result<(), Error> {
    let path = path.as_ref();
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    ))]
    {
        path.symlink_metadata().map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        if kept(Opened::File(path.to_owned())) {
            return Ok(());
        }
        div_platform::shell::reveal(path).map_err(Error::Platform)
    }
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    )))]
    {
        let _ = path;
        Err(Error::PlatformUnavailable)
    }
}

/// The IANA name of the system's time zone, such as `Europe/Stockholm`, or
/// `None` when the system does not say one.
pub fn system_time_zone() -> Option<String> {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    ))]
    {
        div_platform::system_time_zone()
    }
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    )))]
    None
}

/// How far this computer's clock is ahead of UTC now, in seconds. Zero where
/// the system doesn't say it.
pub(crate) fn utc_offset_seconds() -> i32 {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    ))]
    {
        div_platform::utc_offset_seconds()
    }
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    )))]
    0
}

#[cfg(all(
    test,
    any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    )
))]
mod tests {
    use super::*;
    use crate::{HeadlessApp, ViewportMetrics};

    #[test]
    fn links_open_again_after_the_last_headless_app() {
        let app = || {
            let viewport = ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap();
            HeadlessApp::new(viewport).unwrap()
        };
        let link = || Opened::Url("https://div.build/".to_owned());
        assert!(!kept(link()));
        let first = app();
        let second = app();
        assert!(kept(link()));
        drop(first);
        assert!(kept(link()));
        assert_eq!(second.take_opened(), [link(), link()]);
        assert!(kept(link()));
        drop(second);
        assert!(!kept(link()));
        assert!(app().take_opened().is_empty());
    }
}
