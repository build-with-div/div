//! Hand something to the user's desktop: a link to the browser, a file to the
//! file manager.
//!
//! The text never reaches a command interpreter. A link must have one of three
//! schemes and is escaped first, so it is one argument wherever the system
//! puts it on a command line.

use std::path::{Path, PathBuf};

/// The link [`open_url`] hands to the system, or why it does not.
///
/// The scheme must be `http`, `https` or `mailto`. White space around the
/// link is dropped. A control character is refused, and the characters that
/// can end an argument or that a URL cannot hold (a space, quotes, `<`, `>`,
/// `` ` ``, `|`, `^`, `\`) are percent-encoded.
pub fn checked_url(url: &str) -> Result<String, String> {
    let url = url.trim_matches(|c: char| c == ' ' || c.is_ascii_control());
    let refuse = |reason: &str| Err(format!("cannot open `{}`: {reason}", url.escape_debug()));
    if url.len() > 8192 {
        return Err("cannot open a link of more than 8192 bytes".into());
    }
    if url.chars().any(char::is_control) {
        return refuse("it has a control character");
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return refuse("it has no scheme such as `https:`");
    };
    let scheme = scheme.to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" => {
            let host = rest
                .strip_prefix("//")
                .and_then(|rest| rest.split(['/', '?', '#', '\\']).next());
            if host.is_none_or(|host| host.is_empty()) {
                return refuse("it names no host");
            }
        }
        "mailto" => {}
        _ => return refuse("only `http`, `https` and `mailto` links open"),
    }
    let mut checked = format!("{scheme}:");
    for character in rest.chars() {
        match character {
            ' ' | '"' | '\'' | '<' | '>' | '`' | '|' | '^' | '\\' => {
                checked.push_str(&format!("%{:02X}", u32::from(character)));
            }
            character => checked.push(character),
        }
    }
    Ok(checked)
}

/// Open a link in the user's browser, or a `mailto:` link in the mail
/// program. Returns once the system has taken it.
pub fn open_url(url: &str) -> Result<(), String> {
    let url = checked_url(url)?;
    on_own_thread(move || system::open_url(&url))
}

/// Show a file or folder in the file manager, selected in its folder. The
/// path must exist.
pub fn reveal(path: &Path) -> Result<(), String> {
    let path = existing(path)?;
    on_own_thread(move || system::reveal(&path))
}

/// `path` made absolute, without following links, so the link itself shows.
fn existing(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path)
        .map_err(|error| format!("cannot show `{}`: {error}", path.display()))?;
    match absolute.symlink_metadata() {
        Ok(_) => Ok(absolute),
        Err(error) => Err(format!("cannot show `{}`: {error}", absolute.display())),
    }
}

/// The desktop calls pump messages or wait for a reply. On a thread of their
/// own they cannot run a window's callbacks in the middle of the caller.
fn on_own_thread(call: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new()
        .name("div-shell".into())
        .spawn(call)
        .map_err(|error| error.to_string())?
        .join()
        .unwrap_or_else(|_| Err("the call to the desktop failed".into()))
}

/// The `file:` URI of an absolute Unix path (RFC 8089): its bytes, with all
/// but the unreserved characters of RFC 3986 and `/` percent-encoded.
#[cfg(any(test, target_os = "linux"))]
fn file_uri(path: &[u8]) -> String {
    let mut uri = String::from("file://");
    for &byte in path {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

#[cfg(target_os = "windows")]
mod system {
    use std::path::Path;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// COM on this thread for as long as it lives.
    struct Com;

    impl Com {
        fn start() -> Result<Self, String> {
            // SAFETY: balanced by `CoUninitialize` in `drop`.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
                .ok()
                .map_err(|error| error.to_string())?;
            Ok(Self)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: `start` initialized COM on this thread.
            unsafe { CoUninitialize() };
        }
    }

    pub(super) fn open_url(url: &str) -> Result<(), String> {
        let _com = Com::start()?;
        let url = HSTRING::from(url);
        // SAFETY: every string is null-terminated and outlives the call.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &url,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // "If the function succeeds, it returns a value greater than 32."
        if result.0 as usize > 32 {
            Ok(())
        } else {
            Err(format!(
                "Windows could not open the link (code {})",
                result.0 as usize
            ))
        }
    }

    pub(super) fn reveal(path: &Path) -> Result<(), String> {
        let _com = Com::start()?;
        let name = HSTRING::from(path.as_os_str());
        // SAFETY: the item list belongs to this call, which frees it after use.
        unsafe {
            let item = ILCreateFromPathW(&name);
            if item.is_null() {
                return Err(format!("Windows has no item for `{}`", path.display()));
            }
            let result = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
            result.map_err(|error| format!("cannot show `{}`: {error}", path.display()))
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use zbus::zvariant::{OwnedObjectPath, Value};

    /// The desktop portal's OpenURI, which asks the user's browser, or
    /// `xdg-open` where no portal runs.
    pub(super) fn open_url(url: &str) -> Result<(), String> {
        portal_open(url).or_else(|portal| xdg_open(url, &portal.to_string()))
    }

    fn portal_open(url: &str) -> zbus::Result<()> {
        let connection = zbus::blocking::Connection::session()?;
        let proxy = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.OpenURI",
        )?;
        let options: HashMap<&str, Value<'_>> = HashMap::new();
        proxy
            .call::<_, _, OwnedObjectPath>("OpenURI", &("", url, options))
            .map(|_| ())
    }

    /// The file manager's `ShowItems`, or its folder where no file manager
    /// has that.
    pub(super) fn reveal(path: &Path) -> Result<(), String> {
        let shown = show_items(&super::file_uri(path.as_os_str().as_bytes()));
        shown.or_else(|error| {
            let folder = path.parent().unwrap_or(path);
            xdg_open(folder, &error.to_string())
        })
    }

    fn show_items(uri: &str) -> zbus::Result<()> {
        let connection = zbus::blocking::Connection::session()?;
        let proxy = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1",
        )?;
        proxy.call::<_, _, ()>("ShowItems", &(vec![uri], ""))
    }

    fn xdg_open(argument: impl AsRef<std::ffi::OsStr>, earlier: &str) -> Result<(), String> {
        let status = Command::new("xdg-open")
            .arg(argument)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| format!("{earlier}; xdg-open: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{earlier}; xdg-open: {status}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_links_open() {
        for (url, checked) in [
            (
                "https://example.com/a?b=c&d#e",
                "https://example.com/a?b=c&d#e",
            ),
            (" HTTP://example.com\n", "http://example.com"),
            (
                "mailto:ada@example.com?subject=Hi",
                "mailto:ada@example.com?subject=Hi",
            ),
            ("https://example.com/a b", "https://example.com/a%20b"),
            (
                "https://example.com/\" --flag '`<x>|^\\",
                "https://example.com/%22%20--flag%20%27%60%3Cx%3E%7C%5E%5C",
            ),
            ("https://example.com/%20é", "https://example.com/%20é"),
        ] {
            assert_eq!(checked_url(url).as_deref(), Ok(checked), "{url:?}");
        }
        for url in [
            "",
            "example.com",
            "/usr/bin/true",
            "C:\\Windows\\System32\\calc.exe",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ms-settings:display",
            "ftp://example.com",
            "https:",
            "https:///path",
            "http:example.com",
            "https://exa\nmple.com",
            "https://example.com/\0x",
        ] {
            assert!(checked_url(url).is_err(), "{url:?}");
            // Refused before anything reaches the desktop.
            assert!(open_url(url).is_err(), "{url:?}");
        }
        assert!(checked_url(&format!("https://e.com/{}", "a".repeat(9000))).is_err());
    }

    #[test]
    fn revealing_needs_a_path_that_exists() {
        assert!(reveal(Path::new("no/such/file.txt")).is_err());
        assert!(reveal(Path::new("")).is_err());
        let here = existing(Path::new("Cargo.toml")).unwrap();
        assert!(here.is_absolute() && here.ends_with("Cargo.toml"));
    }

    #[test]
    fn a_file_uri_escapes_every_other_byte() {
        assert_eq!(
            file_uri("/home/ada/a b#1%é.txt".as_bytes()),
            "file:///home/ada/a%20b%231%25%C3%A9.txt"
        );
    }
}
