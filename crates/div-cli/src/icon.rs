//! The icon of the app `div build` packages: `[package.metadata.div] icon`.
//!
//! On Windows it goes into the executable, where Explorer and the task bar
//! find it, and into an `.ico` file for the app's installer. On Linux, where
//! an executable has none, a `.desktop` file names it (freedesktop.org Desktop
//! Entry Specification).

use crate::cargo::App;
use crate::Result;
use std::fs;
use std::path::Path;

#[path = "icon_images.rs"]
mod icon_images;
use icon_images::{decode, group, images, is_ico, IconImage};
#[cfg(test)]
use icon_images::{shrink, Square};

/// Give the packaged app its icon, if the manifest names one.
pub fn apply(app: &App, folder: &Path, executable: &Path) -> Result<()> {
    let Some(icon) = &app.icon else {
        return Ok(());
    };
    let path = app.directory().join(icon);
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let named = |reason: String| format!("{}: {reason}", path.display());
    if cfg!(target_os = "windows") {
        let images = images(&bytes).map_err(named)?;
        write_to_executable(executable, &images).map_err(named)?;
        let file = folder.join(format!("{}.ico", app.id.as_deref().unwrap_or(&app.name)));
        fs::write(&file, ico_file(&images))
            .map_err(|error| format!("cannot write {}: {error}", file.display()))
    } else if cfg!(target_os = "macos") {
        // The icon belongs to an `.app` folder, which `div build` does not
        // make yet; a `.desktop` file means nothing there.
        eprintln!(
            "div: warning: an app has no icon on macOS yet, so {} is not used",
            icon.display()
        );
        Ok(())
    } else {
        write_desktop_entry(app, folder, executable, &bytes).map_err(named)
    }
}

/// An `.ico` file: the same directory, whose entries end with the place of the
/// picture in the file instead of its number, and then the pictures.
fn ico_file(images: &[IconImage]) -> Vec<u8> {
    let directory = group(images);
    let (header, entries) = directory.split_at(6);
    let mut file = header.to_vec();
    let mut offset = header.len() + images.len() * 16;
    for (entry, image) in entries.chunks_exact(14).zip(images) {
        file.extend(&entry[..12]);
        file.extend((offset as u32).to_le_bytes());
        offset += image.bytes.len();
    }
    for image in images {
        file.extend(&image.bytes);
    }
    file
}

#[cfg(not(target_os = "windows"))]
fn write_to_executable(_: &Path, _: &[IconImage]) -> Result<()> {
    Err("only Windows executables have an icon".into())
}

#[cfg(target_os = "windows")]
use windows::write_to_executable;

#[cfg(target_os = "windows")]
mod windows {
    use super::{group, IconImage};
    use crate::Result;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn BeginUpdateResourceW(file: *const u16, delete_existing: i32) -> *mut c_void;
        fn UpdateResourceW(
            update: *mut c_void,
            kind: *const u16,
            name: *const u16,
            language: u16,
            data: *const c_void,
            length: u32,
        ) -> i32;
        fn EndUpdateResourceW(update: *mut c_void, discard: i32) -> i32;
    }

    /// A resource type or name given by its number (`MAKEINTRESOURCE`).
    pub(super) const fn number(value: u16) -> *const u16 {
        value as usize as *const u16
    }
    pub(super) const RT_ICON: *const u16 = number(3);
    pub(super) const RT_GROUP_ICON: *const u16 = number(14);

    pub(super) fn write_to_executable(path: &Path, images: &[IconImage]) -> Result<()> {
        let failed = |what: &str| {
            let error = std::io::Error::last_os_error();
            format!("cannot {what} {}: {error}", path.display())
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` ends with a null, every pointer is valid for the
        // length passed with it, and the handle is ended exactly once.
        unsafe {
            let update = BeginUpdateResourceW(wide.as_ptr(), 0);
            if update.is_null() {
                return Err(failed("open"));
            }
            let write = |kind, id: usize, bytes: &[u8]| {
                UpdateResourceW(
                    update,
                    kind,
                    number(id as u16),
                    0,
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                ) != 0
            };
            let written = images
                .iter()
                .enumerate()
                .all(|(index, image)| write(RT_ICON, index + 1, &image.bytes))
                && write(RT_GROUP_ICON, 1, &group(images));
            if !written {
                let message = failed("add the icon to");
                EndUpdateResourceW(update, 1);
                return Err(message);
            }
            if EndUpdateResourceW(update, 0) == 0 {
                return Err(failed("write"));
            }
        }
        Ok(())
    }
}

/// Write `<id>.desktop` and `<id>.png` next to the executable, for a package
/// to install under `share/applications` and `share/icons`.
fn write_desktop_entry(app: &App, folder: &Path, executable: &Path, icon: &[u8]) -> Result<()> {
    if is_ico(icon) {
        return Err("a Linux desktop shows PNG icons, not ICO".into());
    }
    decode(icon)?;
    let id = app.id.as_deref().unwrap_or(&app.name);
    let write = |name: String, bytes: &[u8]| {
        let path = folder.join(name);
        fs::write(&path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))
    };
    let program = executable
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    write(format!("{id}.png"), icon)?;
    write(
        format!("{id}.desktop"),
        desktop_entry(id, app.title.as_deref().unwrap_or(&app.name), &program).as_bytes(),
    )
}

fn desktop_entry(id: &str, name: &str, program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={program}\nIcon={id}\n\
         StartupWMClass={id}\nTerminal=false\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = include_bytes!("../../../brand/icon/icon-64.png");

    #[test]
    fn a_png_becomes_the_sizes_it_covers() {
        let images = images(PNG).unwrap();
        let sizes: Vec<u32> = images.iter().map(|image| image.size.0).collect();
        assert_eq!(sizes, [16, 20, 24, 32, 40, 48, 64]);
        // The header, 16 rows of 4-byte pixels and 16 mask rows of 4 bytes.
        assert_eq!(images[0].bytes.len(), 40 + 16 * 16 * 4 + 16 * 4);
        assert!(super::images(b"text").is_err());
    }

    #[test]
    fn shrinking_takes_the_mean_of_what_shows() {
        let picture = Square {
            size: 2,
            pixels: [
                [200, 0, 0, 255],
                [100, 0, 0, 255],
                [9, 9, 9, 0],
                [9, 9, 9, 0],
            ]
            .concat(),
        };
        // Clear pixels halve the alpha and leave the colour alone.
        assert_eq!(shrink(&picture, 1).pixels, [150, 0, 0, 128]);
    }

    #[test]
    fn an_ico_file_keeps_its_pictures() {
        let written = images(PNG).unwrap();
        // The group resource is an `.ico` directory whose entries end with a
        // 2-byte id in place of the 4-byte offset.
        let mut file = vec![0, 0, 1, 0, 2, 0];
        let mut offset = 6 + 2 * 16;
        for (entry, image) in group(&written)[6..].chunks_exact(14).zip(&written).take(2) {
            file.extend(&entry[..12]);
            file.extend((offset as u32).to_le_bytes());
            offset += image.bytes.len();
        }
        file.extend(&written[0].bytes);
        file.extend(&written[1].bytes);
        let read = images(&file).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read[1].size, (20, 20));
        assert!(read[1].bytes == written[1].bytes);
        assert!(images(&file[..60]).is_err());
    }

    #[test]
    fn a_png_becomes_an_ico_file() {
        let pictures = images(PNG).unwrap();
        let file = ico_file(&pictures);
        // Reserved, type 1 (an icon), 7 pictures. The first is 16 by 16 with
        // 32 bits per pixel, after the 7 entries of 16 bytes.
        assert_eq!(file[..6], [0, 0, 1, 0, 7, 0]);
        assert_eq!(file[6..14], [16, 16, 0, 0, 1, 0, 32, 0]);
        assert_eq!(file[18..22], (6_u32 + 7 * 16).to_le_bytes());
        let read = images(&file).unwrap();
        assert_eq!(read.len(), pictures.len());
        for (read, picture) in read.iter().zip(&pictures) {
            assert_eq!(read.size, picture.size);
            assert!(read.bytes == picture.bytes);
        }
    }

    #[test]
    fn a_desktop_entry_names_the_icon_and_the_window_class() {
        assert_eq!(
            desktop_entry("dev.example.notes", "Notes", "notes"),
            "[Desktop Entry]\nType=Application\nName=Notes\nExec=notes\n\
             Icon=dev.example.notes\nStartupWMClass=dev.example.notes\nTerminal=false\n"
        );
    }

    /// This test's own program, with an icon added to a copy, still runs, and
    /// Windows finds the icon in it.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_finds_the_icon_in_the_executable() {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
        use std::time::{Duration, Instant};
        #[link(name = "shell32")]
        extern "system" {
            fn ExtractIconExW(
                file: *const u16,
                index: i32,
                large: *mut *mut c_void,
                small: *mut *mut c_void,
                count: u32,
            ) -> u32;
        }
        let folder = std::env::temp_dir().join(format!("div-icon-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let copy = folder.join("app.exe");
        fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let wide: Vec<u16> = copy.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the path ends with a null; with index -1 and no arrays the
        // call only counts the icons.
        let count = || unsafe {
            let none = std::ptr::null_mut();
            ExtractIconExW(wide.as_ptr(), -1, none, none, 0)
        };
        let before = count();
        write_to_executable(&copy, &images(PNG).unwrap()).unwrap();
        let after = count();
        let ico = folder.join("app.ico");
        fs::write(&ico, ico_file(&images(PNG).unwrap())).unwrap();
        let wide_ico: Vec<u16> = ico.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: as above.
        let in_file = unsafe {
            let none = std::ptr::null_mut();
            ExtractIconExW(wide_ico.as_ptr(), -1, none, none, 0)
        };
        let runs = std::process::Command::new(&copy).arg("--list").output();
        // On Windows on ARM an emulated x64 image can stay mapped briefly
        // after the child exits. Wait only for that file, then clean up.
        let deadline = Instant::now() + Duration::from_secs(1);
        while let Err(error) = fs::remove_file(&copy) {
            assert!(
                crate::dev::in_use(&error) && Instant::now() < deadline,
                "cannot remove {}: {error}",
                copy.display()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::remove_file(ico).unwrap();
        fs::remove_dir(&folder).unwrap();
        assert_eq!((before, after, in_file), (0, 1, 1));
        assert!(runs.unwrap().status.success());
    }
}
