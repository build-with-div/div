//! Where an application keeps its files.
//!
//! Linux follows the XDG Base Directory Specification 0.8. Windows uses the
//! Known Folders `RoamingAppData` and `LocalAppData`. macOS uses the folders
//! of the user's Library that Apple's File System Programming Guide names for
//! an app's own files and for its caches.

use std::path::PathBuf;

/// The folders of one application. None of them has to exist yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFolders {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
}

/// Check that `id` names a folder of its own directly inside another folder.
///
/// It is one to 128 ASCII letters, digits, `-`, `_` and `.`, and no part
/// between two dots is empty, so it cannot be `..`, name a path or end with a
/// dot, which Windows drops. The first part cannot be a Windows device name
/// such as `con` or `com1`, which Windows opens as the device.
pub fn check_app_id(id: &str) -> Result<(), &'static str> {
    if id.is_empty() || id.len() > 128 {
        return Err("an app id has 1 to 128 characters");
    }
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err("an app id has only ASCII letters, digits, `-`, `_` and `.`");
    }
    if id.split('.').any(str::is_empty) {
        return Err("an app id has no empty part between its dots");
    }
    let first = id
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let numbered = first
        .strip_prefix("com")
        .or_else(|| first.strip_prefix("lpt"))
        .is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit());
    if numbered || matches!(first.as_str(), "con" | "prn" | "aux" | "nul") {
        return Err("an app id does not start with a Windows device name");
    }
    Ok(())
}

/// The folders of the app `id`, a reverse-DNS name such as
/// `dev.example.notes`.
pub fn app_folders(id: &str) -> Result<AppFolders, String> {
    check_app_id(id).map_err(|reason| format!("`{id}`: {reason}"))?;
    #[cfg(target_os = "windows")]
    {
        let roaming = known_folder(true)?;
        let local = known_folder(false)?;
        Ok(windows_folders(id, &roaming, &local))
    }
    #[cfg(target_os = "macos")]
    {
        macos_folders(id, std::env::var_os("HOME"))
            .ok_or_else(|| "HOME is not set to an absolute path".to_owned())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        xdg_folders(id, |name| std::env::var_os(name))
            .ok_or_else(|| "neither HOME nor the XDG folders are set to absolute paths".to_owned())
    }
}

/// `$XDG_DATA_HOME`, `$XDG_CONFIG_HOME` and `$XDG_CACHE_HOME`, or their
/// defaults under `$HOME`. "All paths set in these environment variables must
/// be absolute"; a relative one is invalid and ignored.
#[cfg(any(test, not(any(target_os = "windows", target_os = "macos"))))]
fn xdg_folders(
    id: &str,
    variable: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<AppFolders> {
    let absolute = |name: &str| {
        let path = PathBuf::from(variable(name)?);
        // Both checks, so the test of this rule also runs on Windows.
        (path.is_absolute() || path.to_string_lossy().starts_with('/')).then_some(path)
    };
    let folder = |name: &str, default: &[&str]| {
        let base = absolute(name).or_else(|| {
            let mut home = absolute("HOME")?;
            home.extend(default);
            Some(home)
        })?;
        Some(base.join(id))
    };
    Some(AppFolders {
        data: folder("XDG_DATA_HOME", &[".local", "share"])?,
        config: folder("XDG_CONFIG_HOME", &[".config"])?,
        cache: folder("XDG_CACHE_HOME", &[".cache"])?,
    })
}

/// `~/Library/Application Support/<id>` for data and settings, each in a folder
/// of its own as on Windows, and `~/Library/Caches/<id>`. The settings are not
/// in `~/Library/Preferences`: files there are the system's to write.
#[cfg(any(test, target_os = "macos"))]
fn macos_folders(id: &str, home: Option<std::ffi::OsString>) -> Option<AppFolders> {
    let home = PathBuf::from(home?);
    // Both checks, so the test of this rule also runs on Windows.
    if !home.is_absolute() && !home.to_string_lossy().starts_with('/') {
        return None;
    }
    let library = home.join("Library");
    let support = library.join("Application Support").join(id);
    Some(AppFolders {
        data: support.join("data"),
        config: support.join("config"),
        cache: library.join("Caches").join(id),
    })
}

/// Data and settings follow a user between computers; a cache stays. The
/// first two share the roaming folder, so each has a folder of its own there.
#[cfg(any(test, target_os = "windows"))]
fn windows_folders(id: &str, roaming: &std::path::Path, local: &std::path::Path) -> AppFolders {
    AppFolders {
        data: roaming.join(id).join("data"),
        config: roaming.join(id).join("config"),
        cache: local.join(id).join("cache"),
    }
}

#[cfg(target_os = "windows")]
fn known_folder(roaming: bool) -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_LocalAppData, FOLDERID_RoamingAppData, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };
    let folder = if roaming {
        &FOLDERID_RoamingAppData
    } else {
        &FOLDERID_LocalAppData
    };
    // SAFETY: `folder` is a valid folder id. On success the call returns a
    // null-terminated string this function owns and frees once.
    unsafe {
        let text = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None)
            .map_err(|error| format!("the user's application data folder: {error}"))?;
        let path = PathBuf::from(std::ffi::OsString::from_wide(text.as_wide()));
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::Path;

    #[test]
    fn an_app_id_is_one_folder_name() {
        for id in ["dev.example.notes", "notes", "a-b_c.D9", "com.example"] {
            assert_eq!(check_app_id(id), Ok(()), "{id}");
        }
        let long = "a".repeat(129);
        for id in [
            "",
            ".",
            "..",
            "../x",
            "a/b",
            "a\\b",
            "C:x",
            ".hidden",
            "a.",
            "a..b",
            "con",
            "NUL.app",
            "com1.example",
            "ä",
            "a b",
            "a\0",
            &long,
        ] {
            assert!(check_app_id(id).is_err(), "{id:?}");
            assert!(app_folders(id).is_err(), "{id:?}");
        }
    }

    #[test]
    fn xdg_folders_follow_the_variables_and_ignore_relative_ones() {
        let with = |variables: &'static [(&'static str, &'static str)]| {
            xdg_folders("dev.example.notes", move |name| {
                variables
                    .iter()
                    .find(|(other, _)| *other == name)
                    .map(|(_, value)| OsString::from(value))
            })
        };
        assert_eq!(
            with(&[("HOME", "/home/ada")]),
            Some(AppFolders {
                data: "/home/ada/.local/share/dev.example.notes".into(),
                config: "/home/ada/.config/dev.example.notes".into(),
                cache: "/home/ada/.cache/dev.example.notes".into(),
            })
        );
        let folders = with(&[
            ("HOME", "/home/ada"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_CONFIG_HOME", "relative"),
            ("XDG_CACHE_HOME", ""),
        ])
        .unwrap();
        assert_eq!(folders.data, Path::new("/data/dev.example.notes"));
        assert_eq!(
            folders.config,
            Path::new("/home/ada/.config/dev.example.notes")
        );
        assert_eq!(
            folders.cache,
            Path::new("/home/ada/.cache/dev.example.notes")
        );
        assert_eq!(with(&[("HOME", "home")]), None);
    }

    #[test]
    fn macos_folders_are_in_the_users_library() {
        let folders = |home: &str| macos_folders("dev.example.notes", Some(home.into()));
        assert_eq!(
            folders("/Users/ada"),
            Some(AppFolders {
                data: "/Users/ada/Library/Application Support/dev.example.notes/data".into(),
                config: "/Users/ada/Library/Application Support/dev.example.notes/config".into(),
                cache: "/Users/ada/Library/Caches/dev.example.notes".into(),
            })
        );
        assert_eq!(folders("Users/ada"), None);
        assert_eq!(folders(""), None);
        assert_eq!(macos_folders("dev.example.notes", None), None);
    }

    #[test]
    fn windows_folders_separate_data_settings_and_cache() {
        let folders = windows_folders("notes", Path::new("R"), Path::new("L"));
        assert_eq!(folders.data, Path::new("R").join("notes").join("data"));
        assert_eq!(folders.config, Path::new("R").join("notes").join("config"));
        assert_eq!(folders.cache, Path::new("L").join("notes").join("cache"));
    }

    #[test]
    fn this_computer_has_the_folders() {
        let folders = app_folders("build.div.tests").unwrap();
        for folder in [&folders.data, &folders.config, &folders.cache] {
            assert!(folder.is_absolute(), "{folder:?}");
        }
        // Asking creates nothing.
        assert!(!folders.data.exists());
    }
}
