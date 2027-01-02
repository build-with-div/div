//! The `.app` folder that `div build` makes on macOS: the program, an
//! `Info.plist`, the icon, the assets and the notices.
//!
//! Apple describes the layout in "Placing content in a bundle":
//! <https://developer.apple.com/documentation/bundleresources/placing-content-in-a-bundle>.
//! Everything but the program belongs in `Contents/Resources`, or the bundle
//! can't be signed. An app looks for its assets beside its program, as on the
//! other systems, so a link there leads to them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cargo::App;
use crate::icon::icon_images::{decode, encode, is_ico, shrink};
use crate::Result;

const ICON: &str = "AppIcon";

/// What `div build` says about a finished app.
pub const SIGNING_NOTE: &str = "\
the app has a signature for this Mac only. Signing a release for others is up to you: \
https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution";

/// The folder's name: the name people see, without what a path can't hold.
pub fn folder_name(app: &App) -> String {
    let name = app.title.as_deref().unwrap_or(&app.name);
    let name: String = name
        .chars()
        .map(|character| match character {
            '/' | ':' | '\0' => '-',
            other => other,
        })
        .collect();
    format!("{}.app", name.trim_start_matches('.').trim())
}

/// The program `file_name` in an app's folder.
pub fn program(bundle: &Path, file_name: &std::ffi::OsStr) -> PathBuf {
    bundle.join("Contents/MacOS").join(file_name)
}

/// Write what belongs to the program, which is at its place already, and sign
/// the whole.
pub fn finish(app: &App, bundle: &Path, program: &Path, notices: &Path) -> Result<()> {
    let contents = bundle.join("Contents");
    let resources = contents.join("Resources");
    fs::create_dir_all(&resources)
        .map_err(|error| format!("cannot create {}: {error}", resources.display()))?;
    let icon = match &app.icon {
        Some(icon) => {
            let path = app.directory().join(icon);
            let bytes = fs::read(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let icon = icns(&bytes).map_err(|reason| format!("{}: {reason}", path.display()))?;
            write(&resources.join(format!("{ICON}.icns")), &icon)?;
            true
        }
        None => false,
    };
    let executable = program.file_name().unwrap_or_default().to_string_lossy();
    // The first macOS the app runs on, which the compilers were told too.
    let system = std::env::var("MACOSX_DEPLOYMENT_TARGET").ok();
    let plist = info_plist(
        app,
        &executable,
        icon,
        system.as_deref().unwrap_or(crate::skia::OLDEST_MACOS),
    );
    write(&contents.join("Info.plist"), plist.as_bytes())?;
    if let Some(name) = notices.file_name() {
        super::release::copy_file(notices, &resources.join(name))?;
    }
    let assets = app.directory().join(&app.assets);
    if assets.is_dir() {
        super::release::copy_tree(&assets, &resources.join(&app.assets))?;
        link_assets(program, &app.assets)?;
    }
    sign(bundle)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::write(path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Make `assets` beside the program lead to the one in `Resources`.
#[cfg(unix)]
fn link_assets(program: &Path, assets: &Path) -> Result<()> {
    let link = program.with_file_name(assets);
    let parent = link.parent().unwrap_or(program);
    fs::create_dir_all(parent)
        .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    let mut target = PathBuf::new();
    target.extend(assets.components().map(|_| ".."));
    std::os::unix::fs::symlink(target.join("Resources").join(assets), &link)
        .map_err(|error| format!("cannot link {}: {error}", link.display()))
}

#[cfg(not(unix))]
fn link_assets(_: &Path, _: &Path) -> Result<()> {
    Err("only macOS has app bundles".into())
}

/// Seal the folder. A program on Apple silicon runs only with a signature,
/// and the one the linker gives it doesn't count the files around it.
fn sign(bundle: &Path) -> Result<()> {
    let output = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(bundle)
        .output()
        .map_err(|error| format!("cannot run codesign: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let reason = String::from_utf8_lossy(&output.stderr);
    Err(format!(
        "codesign cannot sign {}: {}",
        bundle.display(),
        reason.trim()
    ))
}

fn info_plist(app: &App, executable: &str, icon: bool, system: &str) -> String {
    let name = app.title.as_deref().unwrap_or(&app.name);
    // macOS reads three numbers there, so `-beta.1` stays out.
    let version = app.version.split(['-', '+']).next().unwrap_or_default();
    let icon = icon.then_some(("CFBundleIconFile", ICON));
    let entries: String = [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", name),
        ("CFBundleExecutable", executable),
        ("CFBundleIdentifier", app.id.as_deref().unwrap_or(&app.name)),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", name),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("LSMinimumSystemVersion", system),
        ("NSPrincipalClass", "NSApplication"),
    ]
    .into_iter()
    .chain(icon)
    .map(|(key, value)| format!("\t<key>{key}</key>\n\t<string>{}</string>\n", xml(value)))
    .chain(opens(app))
    .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{entries}\
         \t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n"
    )
}

/// The files and links for which the system offers the app.
fn opens(app: &App) -> Vec<String> {
    let text = |key: &str, value: &str| format!("<key>{key}</key><string>{}</string>", xml(value));
    let list = |key: &str, values: &[String]| {
        let values: String = values
            .iter()
            .map(|value| format!("<string>{}</string>", xml(value)))
            .collect();
        format!("<key>{key}</key><array>{values}</array>")
    };
    let entry = |key: &str, entries: String| {
        (!entries.is_empty())
            .then(|| format!("\t<key>{key}</key>\n\t<array>\n{entries}\t</array>\n"))
    };
    let files = app
        .files
        .iter()
        .map(|file| {
            format!(
                "\t\t<dict>{}{}{}</dict>\n",
                text("CFBundleTypeName", &file.name),
                text(
                    "CFBundleTypeRole",
                    if file.viewer { "Viewer" } else { "Editor" }
                ),
                list("CFBundleTypeExtensions", &file.extensions),
            )
        })
        .collect();
    let links = (!app.link_schemes.is_empty()).then(|| {
        format!(
            "\t\t<dict>{}{}</dict>\n",
            text(
                "CFBundleURLName",
                app.id.as_deref().unwrap_or(app.name.as_str())
            ),
            list("CFBundleURLSchemes", &app.link_schemes),
        )
    });
    entry("CFBundleDocumentTypes", files)
        .into_iter()
        .chain(entry("CFBundleURLTypes", links.unwrap_or_default()))
        .collect()
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// An `.icns` file with a PNG of each size that the picture covers.
///
/// The file is the word `icns` and its length, then for each picture a type,
/// its length and a PNG, with all lengths counting their own header. The
/// types are those `iconutil` reads.
fn icns(bytes: &[u8]) -> Result<Vec<u8>> {
    const TYPES: [(&[u8; 4], u32); 10] = [
        (b"icp4", 16),
        (b"icp5", 32),
        // 16 points at two pixels to a point, and so on.
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic07", 128),
        (b"ic13", 256),
        (b"ic08", 256),
        (b"ic14", 512),
        (b"ic09", 512),
        (b"ic10", 1024),
    ];
    if is_ico(bytes) {
        return Err("a Mac shows PNG icons, not ICO".into());
    }
    let picture = decode(bytes)?;
    let mut entries = Vec::new();
    for (kind, size) in TYPES {
        // The smallest ones are there in any case, so no app is without one.
        if size <= picture.size || size == 16 {
            let image = encode(&shrink(&picture, size.min(picture.size)))?;
            entries.extend(kind);
            entries.extend((image.len() as u32 + 8).to_be_bytes());
            entries.extend(image);
        }
    }
    let mut file = b"icns".to_vec();
    file.extend((entries.len() as u32 + 8).to_be_bytes());
    file.extend(entries);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(title: Option<&str>) -> App {
        App {
            name: "notes".into(),
            version: "1.2.3-beta.1".into(),
            manifest_path: "/notes/Cargo.toml".into(),
            bins: vec!["notes".into()],
            assets: "assets".into(),
            watch: Vec::new(),
            icon: None,
            id: Some("dev.example.notes".into()),
            title: title.map(str::to_owned),
            files: Vec::new(),
            link_schemes: Vec::new(),
            skia_from_source: false,
            target_folder: "/notes/target".into(),
        }
    }

    #[test]
    fn the_folder_has_the_name_people_see() {
        assert_eq!(folder_name(&app(Some("My Notes"))), "My Notes.app");
        assert_eq!(folder_name(&app(Some("In/Out: 1"))), "In-Out- 1.app");
        assert_eq!(folder_name(&app(None)), "notes.app");
    }

    #[test]
    fn the_property_list_escapes_names_and_has_a_plain_version() {
        let plist = info_plist(&app(Some("Salt & <Pepper>")), "notes", true, "11.0");
        for (key, value) in [
            ("CFBundleName", "Salt &amp; &lt;Pepper&gt;"),
            ("CFBundleIdentifier", "dev.example.notes"),
            ("CFBundleShortVersionString", "1.2.3"),
            ("CFBundleIconFile", "AppIcon"),
        ] {
            let entry = format!("<key>{key}</key>\n\t<string>{value}</string>");
            assert!(plist.contains(&entry), "{key}: {plist}");
        }
        let bare = info_plist(&app(None), "notes", false, "11.0");
        assert!(!bare.contains("CFBundleIconFile"), "{bare}");
    }

    #[test]
    fn the_property_list_names_files_and_links() {
        let plain = info_plist(&app(None), "notes", false, "11.0");
        assert!(!plain.contains("CFBundleDocumentTypes") && !plain.contains("CFBundleURLTypes"));
        let notes = App {
            files: vec![crate::cargo::FileType {
                name: "Note & list".into(),
                extensions: vec!["note".into(), "md".into()],
                viewer: false,
            }],
            link_schemes: vec!["notes".into()],
            ..app(None)
        };
        let plist = info_plist(&notes, "notes", false, "11.0");
        for entry in [
            "<key>CFBundleTypeName</key><string>Note &amp; list</string>",
            "<key>CFBundleTypeRole</key><string>Editor</string>",
            "<key>CFBundleTypeExtensions</key><array><string>note</string><string>md</string></array>",
            "<key>CFBundleURLName</key><string>dev.example.notes</string>",
            "<key>CFBundleURLSchemes</key><array><string>notes</string></array>",
        ] {
            assert!(plist.contains(entry), "{entry}: {plist}");
        }
    }

    #[test]
    fn a_png_becomes_the_sizes_it_covers() {
        let file = icns(include_bytes!("../../../brand/icon/icon-64.png")).unwrap();
        assert_eq!(&file[..4], b"icns");
        let length = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(length(4), file.len());
        let mut sizes = Vec::new();
        let mut at = 8;
        while at < file.len() {
            let picture = decode(&file[at + 8..at + length(at + 4)]).unwrap();
            sizes.push((file[at..at + 4].to_vec(), picture.size));
            at += length(at + 4);
        }
        let expected = [("icp4", 16), ("icp5", 32), ("ic11", 32), ("ic12", 64)];
        assert_eq!(
            sizes,
            expected.map(|(kind, size)| (kind.as_bytes().to_vec(), size))
        );
        assert!(icns(&[0, 0, 1, 0]).is_err());
    }
}
