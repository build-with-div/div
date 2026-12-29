//! Where an app keeps its files.
//!
//! ```no_run
//! use div::paths;
//!
//! # fn main() -> Result<(), div::Error> {
//! // While `App::new("dev.example.notes")` runs:
//! let folders = paths::current()?;
//! folders.create()?;
//! std::fs::write(folders.data.join("notes.json"), "[]")?;
//! # Ok(())
//! # }
//! ```
//!
//! | | Linux | Windows | macOS |
//! | --- | --- | --- | --- |
//! | `data` | `$XDG_DATA_HOME/<id>` | `%APPDATA%\<id>\data` | `~/Library/Application Support/<id>/data` |
//! | `config` | `$XDG_CONFIG_HOME/<id>` | `%APPDATA%\<id>\config` | `~/Library/Application Support/<id>/config` |
//! | `cache` | `$XDG_CACHE_HOME/<id>` | `%LOCALAPPDATA%\<id>\cache` | `~/Library/Caches/<id>` |
//!
//! Linux defaults to `~/.local/share`, `~/.config` and `~/.cache`, as the XDG
//! Base Directory Specification says. The id is the folder's name unchanged,
//! so it has to be one: 1 to 128 ASCII letters, digits, `-`, `_` and `.`,
//! without an empty part between dots, and not a Windows device name.

use crate::style::Error;
use std::cell::RefCell;
use std::path::PathBuf;

/// An app's folders. None of them has to exist yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFolders {
    /// What the user made, or would miss.
    pub data: PathBuf,
    /// Settings.
    pub config: PathBuf,
    /// Files the app can make again. The system may delete them.
    pub cache: PathBuf,
}

impl AppFolders {
    /// Create the three folders, and the ones above them, where missing.
    pub fn create(&self) -> Result<(), Error> {
        for folder in [&self.data, &self.config, &self.cache] {
            std::fs::create_dir_all(folder).map_err(|error| {
                std::io::Error::new(error.kind(), format!("{}: {error}", folder.display()))
            })?;
        }
        Ok(())
    }
}

thread_local! {
    static CURRENT: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn set_current(id: &str) {
    CURRENT.set(Some(id.to_owned()));
}

/// The folders of the app running on this thread, by the id given to
/// [`App::new`](crate::App::new). Creates nothing.
pub fn current() -> Result<AppFolders, Error> {
    match CURRENT.with_borrow(Clone::clone) {
        Some(id) => of(&id),
        None => Err(Error::InvalidArgument(
            "no app with an id runs on this thread: use `paths::of(id)`",
        )),
    }
}

/// The folders of the app `id`. Creates nothing.
pub fn of(id: &str) -> Result<AppFolders, Error> {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    ))]
    {
        let folders = div_platform::paths::app_folders(id).map_err(Error::Platform)?;
        Ok(AppFolders {
            data: folders.data,
            config: folders.config,
            cache: folders.cache,
        })
    }
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "windows", target_os = "windows"),
        all(any(feature = "linux", feature = "windows"), target_os = "macos")
    )))]
    {
        let _ = id;
        Err(Error::PlatformUnavailable)
    }
}
