//! Hand a link to the user's browser, or a file to the file manager.
//!
//! ```no_run
//! div::shell::open_url("https://div.build")?;
//! div::shell::reveal("notes.json")?;
//! # Ok::<(), div::Error>(())
//! ```
//!
//! On a thread that made a [`HeadlessApp`](crate::HeadlessApp) nothing opens:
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

thread_local! {
    /// What a headless app would have opened.
    static KEPT: RefCell<Option<Vec<Opened>>> = const { RefCell::new(None) };
}

/// From now on, keep what this thread opens instead of opening it.
pub(crate) fn keep() {
    KEPT.with_borrow_mut(|kept| {
        kept.get_or_insert_default();
    });
}

pub(crate) fn take_kept() -> Vec<Opened> {
    KEPT.with_borrow_mut(|kept| kept.as_mut().map(std::mem::take).unwrap_or_default())
}

/// Whether this thread keeps `opened`, and does not open it.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
))]
fn kept(opened: Opened) -> bool {
    KEPT.with_borrow_mut(|kept| kept.as_mut().map(|kept| kept.push(opened)).is_some())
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
        all(feature = "windows", target_os = "windows")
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
        all(feature = "windows", target_os = "windows")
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
        all(feature = "windows", target_os = "windows")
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
        all(feature = "windows", target_os = "windows")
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
        all(feature = "windows", target_os = "windows")
    ))]
    {
        div_platform::system_time_zone()
    }
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows")
    )))]
    None
}
