//! Finished Skia archives, so that a first build does not compile Skia.
//!
//! `skia-archives.lock` names each archive with its address and SHA-256. `div`
//! downloads the one that fits the app and this machine, checks it and keeps
//! it in Cargo's home folder. rust-skia's build script then installs it from
//! there, also in a plain `cargo build`; it never downloads anything itself.
//! Every doubt means a build from source, with the reason in words.
//!
//! `.github/workflows/skia-archives.yml` makes the archives and
//! `tools/release/skia_archives.py` the lock (docs/skia-archives.md).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::sha256;

#[cfg(div_checkout)]
const LOCK: &str = include_str!("../../../skia-archives.lock");
#[cfg(not(div_checkout))]
const LOCK: &str = include_str!("../skia-archives.lock");

/// Another lock file, to try archives before they are published. Only its
/// addresses may be files or this machine's own server.
const LOCK_VARIABLE: &str = "DIV_SKIA_LOCK";

/// The folder in Cargo's home folder that keeps the archives.
const STORE: &str = "div-skia";

/// What tells an address in that folder from others.
pub const STORE_IN_ADDRESS: &str = "/div-skia/";

/// A version such as glibc's 2.39 or an MSVC toolset's 14.44.
pub type Version = (u32, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Archive {
    pub target: String,
    /// Cargo's features of `skia-bindings`, sorted.
    features: Vec<String>,
    revision: String,
    address: String,
    /// `None` until the archive is published.
    sha256: Option<String>,
    bytes: u64,
    /// The SHA-256 of the options Skia was compiled with.
    options: String,
    /// The C++ library it was compiled against: an older one lacks functions
    /// that its code calls.
    glibc: Option<Version>,
    msvc: Option<Version>,
    macos: Option<Version>,
}

/// What an app takes from rust-skia.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    pub features: Vec<String>,
    /// A Git revision or an exact binding version prefixed by `crates.io:`.
    pub revision: Option<String>,
}

pub struct Lock {
    archives: Vec<Archive>,
}

impl Lock {
    /// The lock file of this program, or the one that `DIV_SKIA_LOCK` names.
    pub fn read() -> Result<Self, String> {
        let (text, name) = match std::env::var_os(LOCK_VARIABLE) {
            None => (LOCK.to_owned(), "skia-archives.lock".to_owned()),
            Some(path) => {
                let name = format!("{} ({LOCK_VARIABLE})", Path::new(&path).display());
                let text = fs::read_to_string(&path)
                    .map_err(|error| format!("cannot read {name}: {error}"))?;
                (text, name)
            }
        };
        let replaced = std::env::var_os(LOCK_VARIABLE).is_some();
        parse(&text, replaced).map_err(|error| format!("{name}: {error}"))
    }

    /// The archive that new projects use on `target`: its first.
    pub fn first(&self, target: &str) -> Result<&Archive, String> {
        self.archives
            .iter()
            .find(|archive| archive.target == target)
            .ok_or_else(|| format!("there is no finished Skia for {target}"))
            .and_then(published)
    }

    /// The archive for an app, or why there is none.
    pub fn find(&self, target: &str, wanted: &Wanted) -> Result<&Archive, String> {
        self.first(target)?;
        let of_target = || self.archives.iter().filter(|one| one.target == target);
        let same_revision =
            |archive: &&Archive| Some(&archive.revision) == wanted.revision.as_ref();
        if !of_target().any(|archive| same_revision(&archive)) {
            return Err(
                "the finished one is of another version of rust-skia than this app uses".into(),
            );
        }
        of_target()
            .filter(same_revision)
            .find(|archive| archive.features == wanted.features)
            .ok_or_else(|| {
                format!(
                    "no finished one has the features this app needs ({})",
                    wanted.features.join(", ")
                )
            })
            .and_then(published)
    }
}

fn published(archive: &Archive) -> Result<&Archive, String> {
    match archive.sha256 {
        Some(_) => Ok(archive),
        None => Err(format!(
            "the finished one for {} is not published yet",
            archive.target
        )),
    }
}

/// `replaced`: whether the user named another lock file than this program's.
fn parse(text: &str, replaced: bool) -> Result<Lock, String> {
    let lock: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let word = |value: &Value, name: &str| {
        value[name]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("no text for `{name}`"))
    };
    // A published crate and a Git checkout are different native inputs,
    // even if they advertise the same package version.
    let revision = match &lock["skia_bindings"] {
        Value::Null => word(&lock, "rust_skia")?,
        Value::String(version) if !version.is_empty() => format!("crates.io:{version}"),
        _ => return Err("invalid skia_bindings version".into()),
    };
    let entries = lock["archives"].as_array().ok_or("no list `archives`")?;
    let archives = entries
        .iter()
        .map(|entry| {
            let address = word(entry, "url")?;
            check_address(&address, replaced)?;
            let sha256 = match &entry["sha256"] {
                Value::Null => None,
                Value::String(digest)
                    if digest.len() == 64
                        && digest
                            .bytes()
                            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) =>
                {
                    Some(digest.clone())
                }
                other => return Err(format!("{other} is not a SHA-256")),
            };
            let mut features: Vec<String> = entry["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|feature| feature.as_str().map(str::to_owned))
                .collect();
            features.sort();
            let version = |name: &str| match &entry[name] {
                Value::Null => Ok(None),
                value => value
                    .as_str()
                    .and_then(version)
                    .map(Some)
                    .ok_or_else(|| format!("{value} is not a version of {name}")),
            };
            Ok(Archive {
                target: word(entry, "target")?,
                features,
                revision: revision.clone(),
                address,
                sha256,
                bytes: entry["bytes"].as_u64().unwrap_or(0),
                options: word(entry, "gn_args_sha256")?,
                glibc: version("glibc")?,
                msvc: version("msvc")?,
                macos: version("macos")?,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Lock { archives })
}

/// rust-skia finds the archive by its file name.
fn check_address(address: &str, replaced: bool) -> Result<(), String> {
    let local = ["file://", "http://127.0.0.1:", "http://localhost:"];
    let allowed = address.starts_with("https://")
        || replaced && local.iter().any(|start| address.starts_with(start));
    let name = file_name(address);
    let named = name.starts_with("skia-binaries-")
        && name.ends_with(".tar.gz")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c));
    if allowed && named {
        Ok(())
    } else {
        Err(format!("`{address}` is not the address of an archive"))
    }
}

fn file_name(address: &str) -> &str {
    address.rsplit('/').next().unwrap_or_default()
}

/// The first two numbers of a version.
pub fn version(text: &str) -> Option<Version> {
    let mut numbers = text.trim().split('.');
    Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
}

impl Archive {
    /// Whether an app with this archive links here. `None` is a version that
    /// could not be read.
    pub fn fits(&self, glibc: Option<Version>, msvc: Option<Version>) -> Result<(), String> {
        let macos = self.macos.and_then(|_| {
            let out = std::process::Command::new("/usr/bin/sw_vers")
                .arg("-productVersion")
                .output()
                .ok()?;
            out.status.success().then_some(())?;
            version(std::str::from_utf8(&out.stdout).ok()?)
        });
        for (needs, here, name) in [
            (self.macos, macos, "macOS"),
            (self.glibc, glibc, "glibc"),
            (self.msvc, msvc, "the MSVC toolset"),
        ] {
            let Some(needs) = needs else { continue };
            let wanted = format!("the finished one needs {name} {}.{}", needs.0, needs.1);
            match here {
                Some(here) if here >= needs => {}
                Some(here) => {
                    return Err(format!(
                        "{wanted} or later, and this system has {}.{}",
                        here.0, here.1
                    ))
                }
                None => return Err(format!("{wanted} or later, and none was found here")),
            }
        }
        Ok(())
    }

    /// Whether Skia was compiled with these options.
    pub fn has_options(&self, options: &str) -> bool {
        sha256::hex(options.as_bytes()).is_ok_and(|digest| digest == self.options)
    }

    /// Its size for people, or nothing if the lock does not say.
    pub fn size(&self) -> String {
        match self.bytes {
            0 => String::new(),
            bytes => format!(" ({} MB)", bytes.div_ceil(1_000_000)),
        }
    }

    /// The name of its folder in the store. Another archive for the same Skia
    /// features gets another one.
    fn id(&self) -> &str {
        self.sha256.as_deref().map_or("", |digest| &digest[..16])
    }

    /// The address that rust-skia's build script gets, relative to the
    /// binding package. No user's home folder goes into a shared project.
    /// rust-skia fills in `{key}`: if it needs another Skia than this one, it
    /// finds no file.
    fn local_address(&self, depth: usize) -> String {
        format!(
            "file://{}{STORE}/{}/skia-binaries-{{key}}.tar.gz",
            "../".repeat(depth),
            self.id()
        )
    }

    pub fn install(&self, folder: &Path) -> Result<String, String> {
        let (path, depth) = store(folder)?;
        self.fetch(&path)?;
        Ok(self.local_address(depth))
    }

    /// Have the archive in `store`, downloading it if it is not there or is
    /// not what the lock says.
    pub fn fetch(&self, store: &Path) -> Result<(), String> {
        let digest = self.sha256.as_deref().ok_or("it is not published yet")?;
        let folder = store.join(self.id());
        let file = folder.join(file_name(&self.address));
        if digest_of(&file).is_some_and(|found| found == digest) {
            return Ok(());
        }
        fs::create_dir_all(&folder)
            .map_err(|error| format!("{} cannot be made: {error}", folder.display()))?;
        eprintln!("div: downloading a finished Skia{}", self.size());
        // Another `div` may download the same file.
        let partial = folder.join(format!("{}.partial", std::process::id()));
        let result = download(&self.address, &partial).and_then(|()| {
            let found = digest_of(&partial).ok_or("the download left no file")?;
            if found != digest {
                return Err(format!(
                    "the downloaded one has the SHA-256 {found}, not {digest}"
                ));
            }
            fs::rename(&partial, &file)
                .map_err(|error| format!("{} cannot be written: {error}", file.display()))
        });
        if result.is_err() {
            // What is left of it is never used.
            let _ = fs::remove_file(&partial);
        }
        result
    }
}

fn digest_of(file: &Path) -> Option<String> {
    sha256::hex(fs::File::open(file).ok()?).ok()
}

/// One request with `curl`, which Windows has and rust-skia uses too. It says
/// nothing about the app or the system.
fn download(address: &str, file: &Path) -> Result<(), String> {
    // A lock file has only addresses that `check_address` allows.
    let protocols = "=https,http,file";
    let redirects = "=https";
    let output = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--proto", protocols, "--proto-redir", redirects])
        // Without the file `div` compiles Skia, and it asks again at each start.
        // So a server that never answers costs 20 seconds once, not at each
        // retry; those are for an error that comes at once.
        .args(["--connect-timeout", "20", "--retry", "2"])
        .args(["--retry-max-time", "20"])
        .args(["--speed-limit", "1000", "--speed-time", "20"])
        .arg("--output")
        .arg(file)
        .arg(address)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            format!("curl, which downloads the finished one, does not run: {error}")
        })?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let error = error.lines().last().unwrap_or("curl gave no reason").trim();
    Err(format!("the finished one could not be downloaded: {error}"))
}

/// Where the archives go so that `local_address` finds them, for a
/// `skia-bindings` in `folder`.
fn store(folder: &Path) -> Result<(PathBuf, usize), String> {
    let depth = if folder
        .ancestors()
        .nth(3)
        .is_some_and(|path| path.ends_with("git/checkouts"))
    {
        5
    } else if folder
        .ancestors()
        .nth(2)
        .is_some_and(|path| path.ends_with("registry/src"))
    {
        4
    } else {
        return Err(format!(
            "rust-skia is outside Cargo's registry and Git caches in {}",
            folder.display()
        ));
    };
    // `..` leaves a link's target on Unix, and the link itself on Windows.
    let real = if cfg!(windows) {
        folder.to_path_buf()
    } else {
        folder
            .canonicalize()
            .map_err(|error| format!("{} cannot be read: {error}", folder.display()))?
    };
    real.ancestors()
        .nth(depth)
        .map(|home| (home.join(STORE), depth))
        .ok_or_else(|| format!("{} is too near the root", real.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REVISION: &str = "a31b86ba3b767344d39af3b8c30043003d8fc991";
    const LINUX: &str = "x86_64-unknown-linux-gnu";
    const WINDOWS: &str = "x86_64-pc-windows-msvc";

    fn lock_with(address: &str, digest: &str) -> String {
        serde_json::json!({
            "rust_skia": REVISION,
            "archives": [
                { "target": LINUX, "features": ["pdf", "gl"], "url": address, "sha256": digest,
                  "bytes": 11_663_143, "gn_args_sha256": "", "glibc": "2.39" },
                { "target": WINDOWS, "features": ["pdf"], "url": address, "sha256": null,
                  "gn_args_sha256": "", "msvc": "14.44" },
            ],
        })
        .to_string()
    }

    fn wanted(features: &[&str], revision: &str) -> Wanted {
        Wanted {
            features: features.iter().map(|name| (*name).to_owned()).collect(),
            revision: Some(revision.to_owned()),
        }
    }

    /// The program's own lock file can be read, belongs to the Skia that the
    /// workspace pins, and to the options `div` gives it.
    #[test]
    fn the_lock_file_belongs_to_this_skia() {
        let lock = parse(LOCK, false).unwrap();
        for (target, os, arch) in [
            (LINUX, "linux", "x86_64"),
            (WINDOWS, "windows", "x86_64"),
            ("aarch64-unknown-linux-gnu", "linux", "aarch64"),
            ("aarch64-pc-windows-msvc", "windows", "aarch64"),
            ("aarch64-apple-darwin", "macos", "aarch64"),
        ] {
            let options = crate::skia::gn_args_on(os, arch);
            let of_target = || lock.archives.iter().filter(|one| one.target == target);
            assert_eq!(of_target().count(), 1, "{target}");
            for archive in of_target() {
                let place = format!("#{}\"", archive.revision);
                assert!(
                    crate::template::WORKSPACE_LOCKFILE.contains(&place),
                    "skia-archives.lock is of another rust-skia than Cargo.lock: \
                     see docs/skia-archives.md, \"When something changes\""
                );
                assert_eq!(
                    archive.options,
                    sha256::hex(options.as_bytes()).unwrap(),
                    "Skia's options changed: see docs/skia-archives.md, \"When something changes\""
                );
                assert!(archive
                    .address
                    .starts_with("https://github.com/build-with-div/div/releases/download/skia-"));
                // A published archive says what it needs.
                let needs = match os {
                    "linux" => archive.glibc,
                    "windows" => archive.msvc,
                    _ => archive.macos,
                };
                let metal = archive.features.iter().any(|feature| feature == "metal");
                assert_eq!(metal, os == "macos", "{target}");
                assert_eq!(needs.is_some(), archive.sha256.is_some(), "{target}");
            }
        }
    }

    #[test]
    fn registry_archives_require_the_matching_published_bindings() {
        let text = lock_with(
            "https://example.com/skia-binaries-a.tar.gz",
            &"1".repeat(64),
        );
        let mut data: Value = serde_json::from_str(&text).unwrap();
        data["skia_bindings"] = "0.97.2".into();
        let lock = parse(&data.to_string(), false).unwrap();
        let get = |id| lock.find(LINUX, &wanted(&["gl", "pdf"], id)).is_ok();
        assert!(get("crates.io:0.97.2"));
        assert!(!get("crates.io:0.97.1"));
        assert!(!get(REVISION));
        data["skia_bindings"] = "".into();
        assert!(parse(&data.to_string(), false).is_err());
    }

    #[test]
    fn an_app_gets_the_archive_with_its_skia_or_a_reason() {
        let digest = "0".repeat(64);
        let address = "https://example.com/skia-binaries-a.tar.gz";
        let lock = parse(&lock_with(address, &digest), false).unwrap();
        let reason = |target: &str, wanted: &Wanted| lock.find(target, wanted).unwrap_err();
        // In whatever order the features are listed.
        let found = lock.find(LINUX, &wanted(&["gl", "pdf"], REVISION)).unwrap();
        assert_eq!(found, lock.first(LINUX).unwrap());
        assert_eq!(found.size(), " (12 MB)");
        assert_eq!(
            reason(LINUX, &wanted(&["pdf"], REVISION)),
            "no finished one has the features this app needs (pdf)"
        );
        assert_eq!(
            reason(LINUX, &wanted(&["gl", "pdf"], &"b".repeat(40))),
            "the finished one is of another version of rust-skia than this app uses"
        );
        assert_eq!(
            reason(WINDOWS, &wanted(&["pdf"], REVISION)),
            "the finished one for x86_64-pc-windows-msvc is not published yet"
        );
        assert_eq!(
            reason("aarch64-apple-darwin", &wanted(&["pdf"], REVISION)),
            "there is no finished Skia for aarch64-apple-darwin"
        );
    }

    #[test]
    fn an_archive_needs_the_library_it_was_compiled_with() {
        let lock = parse(
            &lock_with("https://a/skia-binaries-a.tar.gz", &"0".repeat(64)),
            false,
        );
        let lock = lock.unwrap();
        let linux = &lock.archives[0];
        assert_eq!(linux.fits(Some((2, 39)), None), Ok(()));
        assert_eq!(linux.fits(Some((2, 100)), None), Ok(()));
        assert_eq!(linux.fits(Some((3, 0)), None), Ok(()));
        assert_eq!(
            linux.fits(Some((2, 35)), None).unwrap_err(),
            "the finished one needs glibc 2.39 or later, and this system has 2.35"
        );
        assert!(linux.fits(None, Some((14, 50))).is_err());
        let windows = &lock.archives[1];
        assert_eq!(windows.fits(None, Some((14, 52))), Ok(()));
        assert!(windows.fits(None, Some((14, 38))).is_err());
        assert_eq!(version("14.44.35207"), Some((14, 44)));
        assert_eq!(version("glibc"), None);
    }

    #[test]
    fn only_https_is_an_address_in_the_programs_own_lock() {
        let digest = "0".repeat(64);
        let reads = |address: &str, replaced| parse(&lock_with(address, &digest), replaced).is_ok();
        for address in [
            "file:///srv/skia-binaries-a.tar.gz",
            "http://127.0.0.1:8000/skia-binaries-a.tar.gz",
        ] {
            assert!(!reads(address, false), "{address}");
            assert!(reads(address, true), "{address}");
        }
        for address in [
            "http://example.com/skia-binaries-a.tar.gz",
            "https://example.com/skia-binaries-a.zip",
            "https://example.com/skia-binaries-a b.tar.gz",
            "https://example.com/other.tar.gz",
        ] {
            assert!(!reads(address, true), "{address}");
        }
        assert!(parse(&lock_with("https://a/skia-binaries-a.tar.gz", "abc"), false).is_err());
    }

    /// The whole way with a file: a good one is kept and not fetched again, a
    /// changed one is fetched again, and one that is not what the lock says
    /// is not kept.
    #[test]
    fn only_a_file_with_the_locked_digest_is_kept() {
        let folder = std::env::temp_dir().join(format!("div-cli-archive-{}", std::process::id()));
        let (source, store) = (folder.join("source"), folder.join("store"));
        fs::create_dir_all(&source).unwrap();
        let origin = source.join("skia-binaries-a.tar.gz");
        fs::write(&origin, "an archive").unwrap();
        let path = origin.to_string_lossy().replace('\\', "/");
        let address = format!("file:///{}", path.trim_start_matches('/'));
        let digest = sha256::hex("an archive".as_bytes()).unwrap();
        let archive = |digest: &str| {
            let lock = parse(&lock_with(&address, digest), true).unwrap();
            lock.archives[0].clone()
        };

        let good = archive(&digest);
        good.fetch(&store).unwrap();
        let kept = store.join(&digest[..16]).join("skia-binaries-a.tar.gz");
        assert_eq!(fs::read(&kept).unwrap(), b"an archive");
        fs::write(&kept, "damaged").unwrap();
        good.fetch(&store).unwrap();
        assert_eq!(fs::read(&kept).unwrap(), b"an archive");
        // Nothing is asked of the source while the kept file is right.
        fs::remove_file(&origin).unwrap();
        good.fetch(&store).unwrap();

        fs::write(&origin, "something else").unwrap();
        let other = "1".repeat(64);
        let error = archive(&other).fetch(&store).unwrap_err();
        assert!(
            error.starts_with("the downloaded one has the SHA-256 "),
            "{error}"
        );
        assert_eq!(fs::read_dir(store.join(&other[..16])).unwrap().count(), 0);
        fs::remove_file(&origin).unwrap();
        let error = archive(&other).fetch(&store).unwrap_err();
        assert!(
            error.starts_with("the finished one could not be downloaded: curl: "),
            "{error}"
        );
    }

    #[test]
    fn the_store_is_where_the_projects_file_points() {
        let home = std::env::temp_dir().join(format!("div-cli-store-{}", std::process::id()));
        let folder = home.join("git/checkouts/rust-skia-1/abc/skia-bindings");
        fs::create_dir_all(&folder).unwrap();
        let (found, depth) = store(&folder).unwrap();
        fs::create_dir_all(&found).unwrap();
        fs::write(found.join("here"), "").unwrap();
        // As the build script reads it, from its own folder.
        assert!(folder.join("../../../../../div-skia/here").is_file());
        let lock = parse(
            &lock_with("https://a/skia-binaries-a.tar.gz", &"0".repeat(64)),
            false,
        );
        let lock = lock.unwrap();
        let address = lock.archives[0].local_address(depth);
        assert_eq!(
            address,
            "file://../../../../../div-skia/0000000000000000/skia-binaries-{key}.tar.gz"
        );
        let registry = home.join("registry/src/index.crates.io-123/skia-bindings-0.97.2");
        fs::create_dir_all(&registry).unwrap();
        let (cache, depth) = store(&registry).unwrap();
        assert_eq!(cache, found);
        assert_eq!(depth, 4);
        assert!(registry.join("../../../../div-skia/here").is_file());
        assert_eq!(
            lock.archives[0].local_address(depth),
            "file://../../../../div-skia/0000000000000000/skia-binaries-{key}.tar.gz"
        );
        assert!(store(&home.join("vendor/skia-bindings")).is_err());
        fs::remove_dir_all(home).unwrap();
    }
}
