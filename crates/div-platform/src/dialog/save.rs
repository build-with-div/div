//! What Div adds to Linux file choosers so that saving keeps its promises: a
//! bare name gets the file type's extension, and no existing file is replaced
//! without a question.

use super::{DialogKind, FileDialog};
use std::path::{Path, PathBuf};

/// A chooser's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Choice {
    /// The chosen paths; none if the user cancelled.
    pub(super) paths: Vec<PathBuf>,
    /// The index of the file type that was selected, where the chooser tells.
    pub(super) filter: Option<usize>,
}

/// Show `dialog` through `ask` and complete a saved file's name.
///
/// The chooser asks before it returns an existing file, but only about the
/// name it returns. Where the extension makes that another existing file, the
/// chooser is shown again with the full name filled in, so that the question
/// is about the file that will be replaced.
pub(super) fn choose<E>(
    dialog: &FileDialog,
    mut ask: impl FnMut(&FileDialog) -> Result<Choice, E>,
    exists: impl Fn(&Path) -> bool,
) -> Result<Vec<PathBuf>, E> {
    let mut dialog = dialog.clone();
    loop {
        let choice = ask(&dialog)?;
        let completed = match choice.paths.as_slice() {
            [path] if dialog.kind == DialogKind::Save => {
                with_extension(path, &dialog, choice.filter)
            }
            _ => None,
        };
        let Some(path) = completed else {
            return Ok(choice.paths);
        };
        if !exists(&path) {
            return Ok(vec![path]);
        }
        dialog.directory = path.parent().map(Path::to_path_buf);
        dialog.file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
    }
}

/// `path` with the first extension of the selected file type, the first type
/// where the chooser does not tell. None if the name stays as it is: it has a
/// dot already, or the file type has no extension of its own.
fn with_extension(path: &Path, dialog: &FileDialog, filter: Option<usize>) -> Option<PathBuf> {
    let filter = dialog.filters.get(filter.unwrap_or(0))?;
    let extension = filter.extensions.first()?.trim_start_matches('.');
    let name = path.file_name()?;
    if extension.is_empty()
        || extension.contains(['*', '?', '[', '/'])
        || name.as_encoded_bytes().contains(&b'.')
        || in_document_portal(path)
    {
        return None;
    }
    let mut full = name.to_owned();
    full.push(".");
    full.push(extension);
    Some(path.with_file_name(full))
}

/// Whether the document portal shares `path` with a sandboxed app. It shares
/// that one name only, so the app cannot write any other beside it.
fn in_document_portal(path: &Path) -> bool {
    let parts: Vec<_> = path.iter().skip(1).map(|part| part.to_str()).collect();
    matches!(
        parts.as_slice(),
        [Some("run"), Some("user"), _, Some("doc"), ..]
            | [Some("run"), Some("flatpak"), Some("doc"), ..]
    )
}

/// Whether zenity must be told to ask before it returns an existing file.
/// Version 3 asks only with `--confirm-overwrite`; since version 4 it always
/// asks. A version that cannot be read is told: at worst it refuses the
/// option, which loses no file.
pub(super) fn needs_confirm_overwrite(version: &str) -> bool {
    let major = version.trim().split('.').next();
    major
        .and_then(|major| major.parse::<u32>().ok())
        .is_none_or(|major| major < 4)
}

/// Whether the D-Bus error `name`, as the answer to the first call to the
/// desktop portal, means that no file chooser is there: nothing provides it,
/// or what provides it did not start.
pub(super) fn portal_is_missing(name: &str) -> bool {
    // The bus passes on why it, or systemd for it, could not start a service.
    const NOT_STARTED: [&str; 2] = [
        "org.freedesktop.DBus.Error.Spawn.",
        "org.freedesktop.systemd1.",
    ];
    matches!(
        name,
        "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.DBus.Error.NameHasNoOwner"
            | "org.freedesktop.DBus.Error.UnknownMethod"
            | "org.freedesktop.DBus.Error.UnknownInterface"
            | "org.freedesktop.DBus.Error.UnknownObject"
            | "org.freedesktop.DBus.Error.NoReply"
            | "org.freedesktop.DBus.Error.Timeout"
            | "org.freedesktop.DBus.Error.TimedOut"
    ) || NOT_STARTED.iter().any(|prefix| name.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::super::FileFilter;
    use super::*;
    use std::convert::Infallible;

    fn filter(name: &str, extensions: &[&str]) -> FileFilter {
        FileFilter {
            name: name.into(),
            extensions: extensions.iter().map(|text| text.to_string()).collect(),
        }
    }

    fn images() -> FileDialog {
        let mut dialog = FileDialog::new(DialogKind::Save);
        dialog.filters = vec![
            filter("PNG", &["png", "apng"]),
            filter("JPEG", &[".jpg"]),
            filter("All files", &["*"]),
            filter("Anything", &[]),
        ];
        dialog
    }

    /// Answer `dialog` once with `path`, where no file exists.
    fn saved(dialog: &FileDialog, path: &str, filter: Option<usize>) -> PathBuf {
        let answer = Choice {
            paths: vec![path.into()],
            filter,
        };
        let mut paths = choose(dialog, |_| Ok::<_, Infallible>(answer.clone()), |_| false).unwrap();
        assert_eq!(paths.len(), 1);
        paths.remove(0)
    }

    #[test]
    fn a_bare_name_gets_the_file_types_extension() {
        let dialog = images();
        let path = |text: &str| PathBuf::from(text);
        assert_eq!(saved(&dialog, "/a/photo", None), path("/a/photo.png"));
        assert_eq!(saved(&dialog, "/a/photo", Some(0)), path("/a/photo.png"));
        assert_eq!(saved(&dialog, "/a/photo", Some(1)), path("/a/photo.jpg"));
        assert_eq!(saved(&dialog, "/a.b/photo", None), path("/a.b/photo.png"));
        // Names with a dot, and types without an extension, stay.
        for name in ["/a/photo.gif", "/a/photo.", "/a/.photo"] {
            assert_eq!(saved(&dialog, name, None), path(name));
        }
        for filter in [2, 3, 4] {
            assert_eq!(saved(&dialog, "/a/photo", Some(filter)), path("/a/photo"));
        }
        let plain = FileDialog::new(DialogKind::Save);
        assert_eq!(saved(&plain, "/a/photo", None), path("/a/photo"));
        // Opening never changes a name.
        let mut open = images();
        open.kind = DialogKind::Open;
        assert_eq!(saved(&open, "/a/photo", None), path("/a/photo"));
    }

    #[test]
    fn a_name_the_document_portal_shares_stays() {
        let dialog = images();
        for name in ["/run/user/1000/doc/a1/photo", "/run/flatpak/doc/a1/photo"] {
            assert_eq!(saved(&dialog, name, None), PathBuf::from(name));
        }
        assert_eq!(
            saved(&dialog, "/run/user/1000/photo", None),
            PathBuf::from("/run/user/1000/photo.png")
        );
    }

    #[test]
    fn an_extension_never_replaces_a_file_unasked() {
        let taken = Path::new("/a/photo.png");
        let mut shown = Vec::new();
        let mut answers = vec!["/a/photo", "/a/photo.png"].into_iter();
        let paths = choose(
            &images(),
            |dialog| {
                shown.push((dialog.directory.clone(), dialog.file_name.clone()));
                Ok::<_, Infallible>(Choice {
                    paths: answers.next().map(PathBuf::from).into_iter().collect(),
                    filter: None,
                })
            },
            |path| path == taken,
        )
        .unwrap();
        assert_eq!(paths, [taken]);
        assert_eq!(
            shown,
            [
                (None, None),
                (Some(PathBuf::from("/a")), Some("photo.png".to_owned())),
            ]
        );

        // Cancelling the second chooser saves nothing.
        let mut answers = vec![vec![PathBuf::from("/a/photo")], Vec::new()].into_iter();
        let paths = choose(
            &images(),
            |_| {
                Ok::<_, Infallible>(Choice {
                    paths: answers.next().unwrap(),
                    filter: None,
                })
            },
            |path| path == taken,
        );
        assert_eq!(paths, Ok(Vec::new()));
        // A failing chooser ends it too.
        assert_eq!(
            choose(&images(), |_| Err("no chooser"), |_| true),
            Err("no chooser")
        );
    }

    #[test]
    fn only_zenity_4_asks_by_itself() {
        for version in ["3.44.0\n", "3.8", "2.32.1", "", "unknown"] {
            assert!(needs_confirm_overwrite(version), "{version:?}");
        }
        for version in ["4.0.1\n", "4", "10.2"] {
            assert!(!needs_confirm_overwrite(version), "{version:?}");
        }
    }

    #[test]
    fn a_portal_that_does_not_start_is_missing() {
        for name in [
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.UnknownMethod",
            "org.freedesktop.DBus.Error.Spawn.ChildExited",
            "org.freedesktop.DBus.Error.Spawn.ServiceNotFound",
            "org.freedesktop.DBus.Error.NoReply",
            "org.freedesktop.DBus.Error.TimedOut",
            "org.freedesktop.DBus.Error.Timeout",
            "org.freedesktop.systemd1.UnitMasked",
        ] {
            assert!(portal_is_missing(name), "{name}");
        }
        // The portal answered: what it says is the dialog's failure.
        for name in [
            "org.freedesktop.DBus.Error.AccessDenied",
            "org.freedesktop.DBus.Error.InvalidArgs",
            "org.freedesktop.DBus.Error.Failed",
            "org.freedesktop.portal.Error.NotAllowed",
        ] {
            assert!(!portal_is_missing(name), "{name}");
        }
    }
}
