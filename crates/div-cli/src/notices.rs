//! The third-party notices `div build` puts beside the app: every package
//! compiled into it, the native libraries inside Skia and the Rust standard
//! library, each with the licence and notice texts it came with.
//!
//! The packages are the ones Cargo reported for this build, so a feature the
//! app leaves off adds nothing. The texts are read from the sources on this
//! machine; nothing is downloaded.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::cargo::{App, Built};
use crate::Result;

/// The file's name in the `dist` folder.
pub const FILE: &str = "THIRD-PARTY-NOTICES.txt";

/// Div's own packages, which are third-party code to the app.
const DIV_REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// The licence texts without a copyright line of their own. A package that
/// declares one of these and carries no licence file gets this copy.
const APACHE_2_0: &str = include_str!("../../../LICENSE");
const MIT: &str = include_str!("licences/MIT.txt");

const RULE: &str = "==============================================================================";

/// Something in the app that others wrote.
#[derive(Debug, Default, PartialEq)]
struct Component {
    name: String,
    version: String,
    /// The licence its manifest declares.
    licence: Option<String>,
    /// Where it comes from.
    source: Option<String>,
    /// Said about it in the list, where its files don't say enough.
    remark: Option<String>,
    texts: Vec<Text>,
}

#[derive(Debug, Clone, PartialEq)]
struct Text {
    /// The file it was read from, relative to its package.
    file: String,
    body: String,
}

/// Write the notices of `built` into `folder`. Returns the components whose
/// licence text is not on this machine.
pub fn write(app: &App, built: &Built, locked: bool, folder: &Path) -> Result<Vec<String>> {
    let arguments: &[&str] = if locked { &["--locked"] } else { &[] };
    let metadata = crate::cargo::metadata(&app.manifest_path, arguments)?;
    let mut components = packages(&metadata, &app.manifest_path, Some(&built.packages))?;
    components.extend(skia(&metadata, built)?);
    components.push(standard_library()?);
    let path = folder.join(FILE);
    fs::write(&path, render(&app.name, &app.version, &components))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(components
        .iter()
        .filter(|component| component.texts.is_empty())
        .map(|component| {
            format!("{} {}", component.name, component.version)
                .trim_end()
                .to_owned()
        })
        .collect())
}

/// The packages linked into the package at `manifest`: what it reaches
/// through normal dependencies, and of those the ones in `compiled`. Its own
/// workspace is the app's code, except for Div.
fn packages(
    metadata: &Value,
    manifest: &Path,
    compiled: Option<&HashSet<String>>,
) -> Result<Vec<Component>> {
    let packages: HashMap<&str, &Value> = list(&metadata["packages"])
        .iter()
        .filter_map(|package| Some((package["id"].as_str()?, package)))
        .collect();
    let nodes: HashMap<&str, &Value> = list(&metadata["resolve"]["nodes"])
        .iter()
        .filter_map(|node| Some((node["id"].as_str()?, node)))
        .collect();
    let members: HashSet<&str> = list(&metadata["workspace_members"])
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let app = packages
        .iter()
        .find(|(_, package)| {
            package["manifest_path"]
                .as_str()
                .and_then(|path| crate::cargo::canonical(Path::new(path)).ok())
                .is_some_and(|path| path == manifest)
        })
        .map(|(id, _)| *id)
        .ok_or_else(|| format!("cargo metadata does not list {}", manifest.display()))?;

    let mut reached = HashSet::new();
    let mut open = vec![app];
    while let Some(id) = open.pop() {
        if !reached.insert(id) {
            continue;
        }
        let Some(node) = nodes.get(id) else { continue };
        open.extend(
            list(&node["deps"])
                .iter()
                .filter(|dependency| {
                    list(&dependency["dep_kinds"])
                        .iter()
                        .any(|kind| kind["kind"].is_null())
                })
                .filter_map(|dependency| dependency["pkg"].as_str()),
        );
    }

    let mut components = Vec::new();
    for id in reached {
        let Some(package) = packages.get(id) else {
            continue;
        };
        let is_div = package["repository"].as_str() == Some(DIV_REPOSITORY);
        if id == app
            || compiled.is_some_and(|compiled| !compiled.contains(id))
            || (members.contains(id) && !is_div)
        {
            continue;
        }
        components.push(component(package)?);
    }
    components.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(components)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn component(package: &Value) -> Result<Component> {
    let text = |key: &str| package[key].as_str().map(str::to_owned);
    let name = text("name").ok_or("a package in cargo metadata has no name")?;
    let manifest = text("manifest_path").ok_or_else(|| format!("{name} has no manifest path"))?;
    let folder = Path::new(&manifest).parent().unwrap_or(Path::new("."));
    // Skia's folder is a whole repository; `skia` picks what is built of it.
    let skip = (name == "skia-bindings").then(|| folder.join("skia"));
    let mut texts = Vec::new();
    collect(folder, folder, skip.as_deref(), &mut texts)?;
    let from_registry = package["source"]
        .as_str()
        .is_some_and(|source| source.starts_with("registry+") || source.starts_with("sparse+"));
    // A package in a repository may leave its licence to the repository.
    if !from_registry && !has_licence_file(folder)? {
        repository_texts(folder, &mut texts)?;
    }
    let licence = text("license");
    let mut remark = None;
    let has_licence = texts.iter().any(|text| is_licence(base_name(&text.file)));
    if !has_licence {
        if let Some(standard) = licence.as_deref().and_then(standard_text) {
            let authors: Vec<&str> = list(&package["authors"])
                .iter()
                .filter_map(Value::as_str)
                .map(|author| author.split(" <").next().unwrap_or(author))
                .collect();
            remark = Some(match authors.as_slice() {
                [] => "The package has no licence file.".to_owned(),
                authors => format!(
                    "The package has no licence file. Its authors: {}.",
                    authors.join(", ")
                ),
            });
            texts.push(standard);
        }
    }
    Ok(Component {
        version: text("version").unwrap_or_default(),
        source: text("repository")
            .or_else(|| text("homepage"))
            .or_else(|| text("source")),
        name,
        licence,
        remark,
        texts,
    })
}

/// The common text of the first licence in `expression` that has one here.
/// Only a plain choice is read; each part of an `AND` needs its own file.
fn standard_text(expression: &str) -> Option<Text> {
    if expression.contains(" AND ") || expression.contains(" WITH ") {
        return None;
    }
    let choices: Vec<&str> = expression
        .split(['/', '(', ')'])
        .flat_map(|part| part.split(" OR "))
        .map(str::trim)
        .collect();
    [("Apache-2.0", APACHE_2_0), ("MIT", MIT)]
        .into_iter()
        .find(|(id, _)| choices.contains(id))
        .map(|(id, body)| Text {
            file: format!("{id} licence"),
            body: body.to_owned(),
        })
}

/// Folders of a package that are not part of what it compiles to.
const NOT_SHIPPED: &[&str] = &[
    "target",
    "test",
    "tests",
    "benches",
    "examples",
    "fuzz",
    "doc",
    "docs",
    "node_modules",
];

/// Add the licence and notice files under `folder`, in name order.
fn collect(root: &Path, folder: &Path, skip: Option<&Path>, texts: &mut Vec<Text>) -> Result<()> {
    let all = folder.file_name().is_some_and(|name| {
        matches!(
            name.to_string_lossy().to_ascii_uppercase().as_str(),
            "LICENSES" | "LICENCES"
        )
    });
    let mut folders = Vec::new();
    for path in entries(folder)? {
        let name = file_name(&path);
        if path.is_dir() {
            let nested = path.join("Cargo.toml").is_file();
            if !name.starts_with('.')
                && !nested
                && !NOT_SHIPPED.contains(&name.as_str())
                && skip != Some(path.as_path())
            {
                folders.push(path);
            }
        } else if is_text(&name) && (all || is_notice(&name)) {
            texts.push(read(root, &path)?);
        }
    }
    for path in folders {
        collect(root, &path, skip, texts)?;
    }
    Ok(())
}

/// The licence and notice files of the nearest folder above `package` that
/// has a licence, up to the root of the repository it stands in.
fn repository_texts(package: &Path, texts: &mut Vec<Text>) -> Result<()> {
    let is_root = |folder: &Path| folder.join(".git").exists();
    if is_root(package) || !package.ancestors().any(is_root) && !in_workspace(package) {
        return Ok(());
    }
    for folder in package.ancestors().skip(1) {
        if has_licence_file(folder)? {
            for path in entries(folder)? {
                let name = file_name(&path);
                if path.is_file() && is_text(&name) && is_notice(&name) {
                    texts.push(read(folder, &path)?);
                }
            }
            return Ok(());
        }
        if is_root(folder) {
            break;
        }
    }
    Ok(())
}

/// Whether a folder above `package` is a Cargo workspace: sources unpacked
/// from an archive have no `.git`.
fn in_workspace(package: &Path) -> bool {
    package.ancestors().skip(1).any(|folder| {
        fs::read_to_string(folder.join("Cargo.toml"))
            .is_ok_and(|manifest| manifest.lines().any(|line| line.trim() == "[workspace]"))
    })
}

fn has_licence_file(folder: &Path) -> Result<bool> {
    Ok(entries(folder)?.iter().any(|path| {
        let name = file_name(path);
        path.is_file() && is_text(&name) && is_licence(&name)
    }))
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>> {
    let failed = |error| format!("cannot read {}: {error}", folder.display());
    let mut paths = fs::read_dir(folder)
        .map_err(failed)?
        .map(|entry| entry.map(|entry| entry.path()).map_err(failed))
        .collect::<Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn base_name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

fn read(root: &Path, path: &Path) -> Result<Text> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(Text {
        file: path
            .strip_prefix(root)
            .unwrap_or(path)
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        body: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

/// Whether a file name can hold prose: `LICENSE`, `LICENSE.md`, `LICENSE-MIT`,
/// `LICENSE.Apache`, and not `license.rs`.
fn is_text(name: &str) -> bool {
    match name.rsplit_once('.') {
        None => true,
        Some((_, extension)) => {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "txt" | "text" | "md" | "markdown" | "rst" | "apache" | "mit" | "bsd" | "ijg"
            ) || extension.starts_with(|character: char| character.is_ascii_digit())
        }
    }
}

/// Whether `name` is `word`, or `word` and something after a separator.
fn starts_with_word(name: &str, words: &[&str]) -> bool {
    let name = name.to_ascii_uppercase();
    words.iter().any(|word| {
        name.strip_prefix(word).is_some_and(|rest| {
            let rest = rest.strip_prefix('S').unwrap_or(rest);
            !rest.starts_with(|character: char| character.is_ascii_alphanumeric())
        })
    })
}

fn is_licence(name: &str) -> bool {
    starts_with_word(name, &["LICENSE", "LICENCE", "COPYING", "UNLICENSE", "OFL"])
}

fn is_notice(name: &str) -> bool {
    is_licence(name)
        || starts_with_word(
            name,
            &[
                "NOTICE",
                "COPYRIGHT",
                "THIRD_PARTY",
                "THIRD-PARTY",
                "THIRDPARTY",
                "PATENT",
            ],
        )
}

/// A library in Skia's build: the names of its static libraries without
/// `lib`, what it is, its texts under Skia's source, and the copies of those
/// texts that `div build` carries (in the same order), for a build whose Skia
/// came without its sources.
struct NativeLibrary {
    libraries: &'static [&'static str],
    name: &'static str,
    source: &'static str,
    files: &'static [&'static str],
    copies: &'static [&'static str],
}

/// The rust-skia revision whose Skia source holds the files that
/// `licences/skia` reproduces. A test holds it equal to the revision the
/// workspace pins, so that an update of Skia cannot leave old texts behind.
#[cfg(test)]
const COPIES_REVISION: &str = "a31b86ba3b767344d39af3b8c30043003d8fc991";

/// A library whose licence text `div build` does not carry yet: a build that
/// lacks its text only warns, while any other missing text is an error.
pub struct Pending {
    pub name: &'static str,
    /// Its licence, as licensing/dependencies.toml records it.
    pub licence: &'static str,
    /// What says so.
    pub according_to: &'static str,
    /// Where an app author finds the text.
    pub text_at: &'static str,
}

pub const PENDING: &[Pending] = &[Pending {
    name: "ICU",
    licence: "Unicode-3.0",
    according_to: "ICU's published licence",
    text_at: "the file LICENSE of ICU 74.2's release, \
              https://github.com/unicode-org/icu/releases/tag/release-74-2",
}];

impl Pending {
    /// What the notices and `div build`'s warning say about it.
    pub fn statement(&self) -> String {
        format!(
            "{} is part of this app. Its licence is {} according to {}; its text is not \
             included in this version of Div yet. It is in {}.",
            self.name, self.licence, self.according_to, self.text_at
        )
    }
}

/// The entry of `PENDING` for the library `name`.
pub fn pending(name: &str) -> Option<&'static Pending> {
    PENDING.iter().find(|pending| pending.name == name)
}

/// What Skia's build makes a static library for. Skia links them all into one.
const NATIVE: &[NativeLibrary] = &[
    NativeLibrary {
        libraries: &[
            "skia",
            "skcms",
            "skottie",
            "skparagraph",
            "skresources",
            "sksg",
            "skshaper",
            "skunicode_core",
            "skunicode_icu",
            "svg",
        ],
        name: "Skia",
        source: "https://skia.org",
        files: &["LICENSE"],
        copies: &[include_str!("licences/skia/LICENSE-skia")],
    },
    NativeLibrary {
        libraries: &["brotli"],
        name: "Brotli",
        source: "https://github.com/google/brotli",
        files: &["third_party/externals/brotli/LICENSE"],
        copies: &[include_str!("licences/skia/LICENSE-brotli")],
    },
    NativeLibrary {
        libraries: &["expat"],
        name: "Expat",
        source: "https://libexpat.github.io",
        files: &["third_party/externals/expat/COPYING"],
        copies: &[include_str!("licences/skia/LICENSE-expat")],
    },
    NativeLibrary {
        libraries: &["freetype", "freetype2"],
        name: "FreeType",
        source: "https://freetype.org",
        // FreeType offers two licences; this is the text of the one that
        // licensing/dependencies.toml names, with the state of that choice.
        files: &["third_party/externals/freetype/docs/FTL.TXT"],
        copies: &[include_str!("licences/skia/LICENSE-freetype-FTL.TXT")],
    },
    NativeLibrary {
        libraries: &["harfbuzz"],
        name: "HarfBuzz",
        source: "https://harfbuzz.github.io",
        // The second is the licence of src/ms-use, Microsoft's data from
        // which HarfBuzz generates its table for the Universal Shaping Engine.
        files: &[
            "third_party/externals/harfbuzz/COPYING",
            "third_party/externals/harfbuzz/src/ms-use/COPYING",
        ],
        copies: &[
            include_str!("licences/skia/LICENSE-harfbuzz"),
            include_str!("licences/skia/LICENSE-harfbuzz-ms-use"),
        ],
    },
    NativeLibrary {
        libraries: &["icu"],
        name: "ICU",
        source: "https://icu.unicode.org",
        files: &["third_party/externals/icu/LICENSE"],
        copies: &[],
    },
    NativeLibrary {
        libraries: &["jpeg", "jpeg12", "jpeg16"],
        name: "libjpeg-turbo",
        source: "https://libjpeg-turbo.org",
        files: &[
            "third_party/externals/libjpeg-turbo/LICENSE.md",
            "third_party/externals/libjpeg-turbo/README.ijg",
        ],
        copies: &[
            include_str!("licences/skia/LICENSE-libjpeg-turbo.md"),
            include_str!("licences/skia/LICENSE-libjpeg-turbo-README.ijg"),
        ],
    },
    NativeLibrary {
        libraries: &["png"],
        name: "libpng",
        source: "http://www.libpng.org/pub/png/libpng.html",
        files: &["third_party/externals/libpng/LICENSE"],
        copies: &[include_str!("licences/skia/LICENSE-libpng")],
    },
    NativeLibrary {
        libraries: &["webp", "webp_sse41"],
        name: "libwebp",
        source: "https://chromium.googlesource.com/webm/libwebp",
        files: &["third_party/externals/libwebp/COPYING"],
        copies: &[include_str!("licences/skia/LICENSE-libwebp")],
    },
    NativeLibrary {
        libraries: &["wuffs"],
        name: "Wuffs",
        source: "https://github.com/google/wuffs",
        files: &["third_party/externals/wuffs/LICENSE"],
        copies: &[include_str!("licences/skia/LICENSE-wuffs")],
    },
    NativeLibrary {
        libraries: &["zlib"],
        name: "zlib",
        source: "https://zlib.net",
        files: &["third_party/externals/zlib/LICENSE"],
        copies: &[include_str!("licences/skia/LICENSE-zlib")],
    },
];

/// Skia and the libraries built into it, from the static libraries in the
/// output folder of `skia-bindings`.
fn skia(metadata: &Value, built: &Built) -> Result<Vec<Component>> {
    let Some(package) = list(&metadata["packages"])
        .iter()
        .find(|package| package["name"] == "skia-bindings")
    else {
        return Ok(Vec::new());
    };
    let Some((_, out)) = built
        .out_dirs
        .iter()
        .find(|(id, _)| package["id"] == id.as_str())
    else {
        return Ok(Vec::new());
    };
    let source = match std::env::var_os("SKIA_SOURCE_DIR") {
        Some(folder) => PathBuf::from(folder),
        None => {
            Path::new(package["manifest_path"].as_str().unwrap_or_default()).with_file_name("skia")
        }
    };
    native_components(&out.join("skia"), &source)
}

/// The components of the static libraries in `out`, with their texts under
/// `source`. A prebuilt Skia comes without its libraries' sources: then a
/// component gets the copies `div build` carries, or no text if it has none.
fn native_components(out: &Path, source: &Path) -> Result<Vec<Component>> {
    let mut found: BTreeMap<&str, Component> = BTreeMap::new();
    for path in entries(out)? {
        let name = file_name(&path);
        let Some(library) = name
            .strip_suffix(".a")
            .or_else(|| name.strip_suffix(".lib"))
            .map(|stem| stem.strip_prefix("lib").unwrap_or(stem))
        else {
            continue;
        };
        // rust-skia's own glue, which its package entry covers.
        if library == "skia-bindings" {
            continue;
        }
        let Some(known) = NATIVE
            .iter()
            .find(|native| native.libraries.contains(&library))
        else {
            return Err(format!(
                "{} is a library this version of `div build` has no notice for",
                path.display()
            ));
        };
        if found.contains_key(known.name) {
            continue;
        }
        let files: Vec<PathBuf> = known.files.iter().map(|file| source.join(file)).collect();
        let texts: Vec<Text> = if files.iter().all(|file| file.is_file()) {
            files
                .iter()
                .map(|file| read(source, file))
                .collect::<Result<_>>()?
        } else {
            known
                .files
                .iter()
                .zip(known.copies)
                .map(|(file, body)| Text {
                    file: (*file).to_owned(),
                    body: (*body).to_owned(),
                })
                .collect()
        };
        let mut remark = (known.name != "Skia").then(|| "Built into Skia.".to_owned());
        let mut licence = None;
        if let (Some(pending), true) = (pending(known.name), texts.is_empty()) {
            licence = Some(pending.licence.to_owned());
            remark = Some(format!("Built into Skia. {}", pending.statement()));
        }
        found.insert(
            known.name,
            Component {
                name: known.name.to_owned(),
                licence,
                source: Some(known.source.to_owned()),
                remark,
                texts,
                ..Component::default()
            },
        );
    }
    Ok(found.into_values().collect())
}

/// The Rust standard library, from the notices the toolchain carries.
fn standard_library() -> Result<Component> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
    let ask = |arguments: &[&str]| {
        Command::new(&rustc)
            .args(arguments)
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .map_err(|error| format!("cannot run rustc: {error}"))
    };
    let folder = Path::new(&ask(&["--print", "sysroot"])?).join("share/doc/rust");
    let version = ask(&["--version"])?;
    let mut texts = Vec::new();
    let page = folder.join("COPYRIGHT-library.html");
    if page.is_file() {
        let mut text = read(&folder, &page)?;
        text.body = plain_text(&text.body);
        texts.push(text);
        texts.push(Text {
            file: "Apache-2.0 licence".to_owned(),
            body: APACHE_2_0.to_owned(),
        });
    } else {
        // Toolchains before that page have the plain files.
        for name in ["COPYRIGHT", "LICENSE-APACHE", "LICENSE-MIT"] {
            let path = folder.join(name);
            if path.is_file() {
                texts.push(read(&folder, &path)?);
            }
        }
    }
    Ok(Component {
        name: "The Rust standard library".to_owned(),
        version: version.split(' ').nth(1).unwrap_or_default().to_owned(),
        licence: Some("MIT OR Apache-2.0".to_owned()),
        source: Some("https://www.rust-lang.org".to_owned()),
        remark: None,
        texts,
    })
}

/// The text of the toolchain's notices page: its body without markup.
fn plain_text(html: &str) -> String {
    let body = html.split_once("<body").map_or(html, |(_, body)| body);
    let mut text = String::with_capacity(body.len());
    let mut rest = body.split_once('>').map_or(body, |(_, rest)| rest);
    while let Some((before, tag)) = rest.split_once('<') {
        text.push_str(before);
        rest = tag.split_once('>').map_or("", |(_, rest)| rest);
    }
    text.push_str(rest);
    for (entity, character) in [
        ("&#34;", "\""),
        ("&#39;", "'"),
        ("&#60;", "<"),
        ("&#62;", ">"),
        ("&quot;", "\""),
        ("&lt;", "<"),
        ("&gt;", ">"),
        // Last, so that `&amp;lt;` stays `&lt;`.
        ("&#38;", "&"),
        ("&amp;", "&"),
    ] {
        text = text.replace(entity, character);
    }
    let mut result = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines().map(str::trim_end) {
        blank = if line.is_empty() { blank + 1 } else { 0 };
        if blank < 2 {
            result.push_str(line);
            result.push('\n');
        }
    }
    result.trim_matches('\n').to_owned() + "\n"
}

/// The whole file: the list of components, then each different text once.
fn render(app: &str, version: &str, components: &[Component]) -> String {
    let mut texts: Vec<(String, Vec<String>)> = Vec::new();
    let mut numbers: HashMap<String, usize> = HashMap::new();
    let mut entries = String::new();
    for component in components {
        let title = format!("{} {}", component.name, component.version);
        let title = title.trim_end();
        let mut used = Vec::new();
        for text in &component.texts {
            let body = normalized(&text.body);
            let number = *numbers.entry(body.clone()).or_insert_with(|| {
                texts.push((body, Vec::new()));
                texts.len()
            });
            let owners = &mut texts[number - 1].1;
            let owner = format!("{title} ({})", text.file);
            if !owners.contains(&owner) {
                owners.push(owner);
            }
            if !used.contains(&number) {
                used.push(number);
            }
        }
        let _ = writeln!(entries, "{title}");
        if let Some(licence) = &component.licence {
            let _ = writeln!(entries, "    Licence: {licence}");
        }
        if let Some(source) = &component.source {
            let _ = writeln!(entries, "    Source: {source}");
        }
        if let Some(remark) = &component.remark {
            let _ = writeln!(entries, "    {remark}");
        }
        if used.is_empty() && pending(&component.name).is_some() {
            // Its remark says why the text is missing and where it is.
        } else if used.is_empty() {
            entries.push_str("    Its licence text was not found when the app was built.\n");
        } else {
            let used: Vec<String> = used.iter().map(usize::to_string).collect();
            let _ = writeln!(entries, "    Texts: {}", used.join(", "));
        }
        entries.push('\n');
    }

    let mut file = format!(
        "Third-party notices for {app} {version}\n\n\
         This app contains the software listed here. The licence and notice texts of\n\
         each entry follow the list, under the numbers it gives.\n\n{RULE}\nSoftware\n{RULE}\n\n\
         {entries}"
    );
    for (index, (body, owners)) in texts.iter().enumerate() {
        let _ = write!(file, "{RULE}\nText {}\n", index + 1);
        for owner in owners {
            let _ = writeln!(file, "  {owner}");
        }
        let _ = write!(file, "{RULE}\n\n{body}\n");
    }
    file
}

/// A text with `\n` line ends and nothing after its lines, so that copies
/// that differ only there are one.
fn normalized(body: &str) -> String {
    let body = body.strip_prefix('\u{feff}').unwrap_or(body);
    let mut result = String::with_capacity(body.len());
    for line in body.lines() {
        result.push_str(line.trim_end());
        result.push('\n');
    }
    result.trim_matches('\n').to_owned() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("div-notices-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(crate::cargo::canonical(&path).unwrap())
        }

        fn file(&self, path: &str, body: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, body).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn package(name: &str, manifest: &Path, source: Option<&str>) -> Value {
        serde_json::json!({
            "id": name, "name": name, "version": "1.0.0", "license": "MIT",
            "manifest_path": manifest, "source": source, "authors": ["A Person <a@example.org>"],
            "repository": format!("https://example.org/{name}"),
        })
    }

    fn files(component: &Component) -> Vec<&str> {
        component
            .texts
            .iter()
            .map(|text| text.file.as_str())
            .collect()
    }

    fn repository() -> PathBuf {
        crate::cargo::canonical(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
    }

    #[test]
    fn licence_and_notice_files_are_told_from_code() {
        for name in [
            "LICENSE",
            "LICENSE-MIT",
            "license-apache-2.0",
            "LICENSE.md",
            "LICENSE.Apache-2.0",
            "LICENCE.txt",
            "COPYING",
            "UNLICENSE",
            "OFL.txt",
            "NOTICE",
            "NOTICES.txt",
            "THIRD_PARTY.md",
            "COPYRIGHT",
        ] {
            assert!(is_text(name) && is_notice(name), "{name}");
        }
        for name in [
            "license.rs",
            "Licensing.md",
            "licenses.toml",
            "copyright_header.py",
            "Readme.md",
            "noticeboard.txt",
            "offline.md",
            "OFL.woff2",
        ] {
            assert!(!(is_text(name) && is_notice(name)), "{name}");
        }
    }

    #[test]
    fn a_package_gives_its_own_files_and_vendored_ones_but_not_its_tests() {
        let folder = Folder::new("package");
        let manifest = folder.file("Cargo.toml", "");
        folder.file("LICENSE-MIT", "mit");
        folder.file("NOTICE", "notice");
        folder.file("fonts/OFL.txt", "ofl");
        folder.file("vendor/LICENSES/Zlib.txt", "zlib");
        folder.file("src/license.rs", "code");
        folder.file("tests/data/LICENSE", "test data");
        folder.file("other/Cargo.toml", "");
        folder.file("other/LICENSE", "another package");
        let component = component(&package(
            "a",
            &manifest,
            Some("registry+https://example.org"),
        ))
        .unwrap();
        assert_eq!(
            files(&component),
            [
                "LICENSE-MIT",
                "NOTICE",
                "fonts/OFL.txt",
                "vendor/LICENSES/Zlib.txt"
            ]
        );
        assert_eq!(component.remark, None);
    }

    #[test]
    fn a_package_in_a_repository_uses_the_repositorys_licence() {
        let folder = Folder::new("repository");
        folder.file("LICENSE", "outside");
        folder.file("repo/.git/HEAD", "");
        folder.file("repo/LICENSE", "the repository's");
        folder.file("repo/NOTICE", "its notice");
        let bare = folder.file("repo/crates/bare/Cargo.toml", "");
        folder.file("repo/crates/bare/THIRD_PARTY.md", "ports");
        let own = folder.file("repo/crates/own/Cargo.toml", "");
        folder.file("repo/crates/own/LICENSE", "its own");
        let source = Some("git+https://example.org/repo#0");
        assert_eq!(
            files(&component(&package("bare", &bare, source)).unwrap()),
            ["THIRD_PARTY.md", "LICENSE", "NOTICE"]
        );
        assert_eq!(
            files(&component(&package("own", &own, source)).unwrap()),
            ["LICENSE"]
        );
        // The search ends at the repository's root.
        fs::remove_file(folder.0.join("repo/LICENSE")).unwrap();
        let bare = component(&package("bare", &bare, source)).unwrap();
        assert_eq!(files(&bare), ["THIRD_PARTY.md", "MIT licence"]);
    }

    #[test]
    fn a_package_without_a_licence_file_gets_the_common_text() {
        let folder = Folder::new("standard");
        let manifest = folder.file("Cargo.toml", "");
        let mut package = package("a", &manifest, Some("registry+https://example.org"));
        let found = component(&package).unwrap();
        assert_eq!(found.texts[0].body, MIT);
        assert_eq!(
            found.remark.as_deref(),
            Some("The package has no licence file. Its authors: A Person.")
        );
        for (licence, text) in [
            ("MIT OR Apache-2.0", Some("Apache-2.0 licence")),
            ("MIT/Apache-2.0", Some("Apache-2.0 licence")),
            ("Zlib OR MIT", Some("MIT licence")),
            // These need a text this program does not have.
            ("Zlib", None),
            ("MIT AND Zlib", None),
        ] {
            package["license"] = licence.into();
            let found = component(&package).unwrap();
            assert_eq!(files(&found).first().copied(), text, "{licence}");
        }
    }

    #[test]
    fn only_compiled_normal_dependencies_of_others_are_listed() {
        let folder = Folder::new("graph");
        let source = Some("registry+https://example.org");
        let manifest = |name: &str| {
            folder.file(&format!("{name}/LICENSE"), name);
            folder.file(&format!("{name}/Cargo.toml"), "")
        };
        let mut packages_: Vec<Value> = ["used", "off", "build-only", "dev-only", "deep"]
            .iter()
            .map(|name| package(name, &manifest(name), source))
            .collect();
        let app = manifest("app");
        packages_.push(package("app", &app, None));
        packages_.push(package("app-core", &manifest("app-core"), None));
        let mut div = package("divui", &manifest("divui"), None);
        div["repository"] = DIV_REPOSITORY.into();
        packages_.push(div);
        let dependency = |name: &str, kind: Value| serde_json::json!({ "pkg": name, "dep_kinds": [{ "kind": kind }] });
        let metadata = serde_json::json!({
            "packages": packages_,
            "workspace_members": ["app", "app-core", "divui"],
            "resolve": { "nodes": [
                { "id": "app", "deps": [
                    dependency("used", Value::Null), dependency("off", Value::Null),
                    dependency("app-core", Value::Null), dependency("divui", Value::Null),
                    dependency("build-only", "build".into()), dependency("dev-only", "dev".into()),
                ] },
                { "id": "app-core", "deps": [dependency("deep", Value::Null)] },
            ] },
        });
        let compiled = [
            "app",
            "app-core",
            "used",
            "build-only",
            "dev-only",
            "deep",
            "divui",
        ]
        .map(str::to_owned)
        .into();
        let found = packages(&metadata, &app, Some(&compiled)).unwrap();
        let names: Vec<_> = found.iter().map(|found| found.name.as_str()).collect();
        assert_eq!(names, ["deep", "divui", "used"]);
    }

    #[test]
    fn skias_libraries_are_read_from_its_build() {
        let folder = Folder::new("skia");
        for name in [
            "out/libskia.a",
            "out/skparagraph.lib",
            "out/libskia-bindings.a",
            "out/libjpeg.lib",
            "out/libjpeg12.lib",
            "out/libicu.a",
            "out/icudtl.dat",
            "source/LICENSE",
            "source/third_party/externals/libjpeg-turbo/LICENSE.md",
            "source/third_party/externals/libjpeg-turbo/README.ijg",
            "source/third_party/externals/zlib/LICENSE",
        ] {
            folder.file(name, name);
        }
        let out = folder.0.join("out");
        let found = native_components(&out, &folder.0.join("source")).unwrap();
        let summary: Vec<_> = found
            .iter()
            .map(|component| (component.name.as_str(), component.texts.len()))
            .collect();
        // ICU's text is not there, and zlib was not built.
        assert_eq!(summary, [("ICU", 0), ("Skia", 1), ("libjpeg-turbo", 2)]);

        folder.file("out/libnew.a", "");
        let error = native_components(&out, &folder.0.join("source")).unwrap_err();
        assert!(error.contains("libnew.a"), "{error}");
    }

    #[test]
    fn the_copies_belong_to_the_pinned_skia() {
        let lock = fs::read_to_string(repository().join("Cargo.lock")).unwrap();
        let entry = lock
            .split("[[package]]")
            .find(|entry| entry.contains("name = \"skia-bindings\""))
            .expect("skia-bindings is in Cargo.lock");
        assert!(
            entry.contains(&format!("#{COPIES_REVISION}\"")),
            "licences/skia holds the texts of rust-skia {COPIES_REVISION}; Cargo.lock pins {entry}: \
             copy the texts of the new revision and change COPIES_REVISION"
        );
        for native in NATIVE {
            let expected = if pending(native.name).is_some() {
                0
            } else {
                native.files.len()
            };
            assert_eq!(native.copies.len(), expected, "{}", native.name);
        }
    }

    #[test]
    fn a_build_without_skias_sources_gets_every_text() {
        let folder = Folder::new("prebuilt");
        for native in NATIVE {
            folder.file(&format!("out/lib{}.a", native.libraries[0]), "");
        }
        let found = native_components(&folder.0.join("out"), &folder.0.join("absent")).unwrap();
        assert_eq!(found.len(), NATIVE.len());
        for component in &found {
            let native = NATIVE
                .iter()
                .find(|native| native.name == component.name)
                .unwrap();
            if pending(native.name).is_some() {
                assert!(component.texts.is_empty(), "{}", native.name);
                let statement = PENDING[0].statement();
                assert_eq!(
                    component.remark.as_deref(),
                    Some(format!("Built into Skia. {statement}").as_str())
                );
            } else {
                assert_eq!(files(component), native.files, "{}", native.name);
                assert!(component
                    .texts
                    .iter()
                    .all(|text| !text.body.trim().is_empty()));
            }
        }
        let file = render("app", "1.0.0", &found);
        for native in NATIVE {
            assert!(file.contains(native.name), "{}", native.name);
        }
        let icu = file
            .split("\nICU\n")
            .nth(1)
            .unwrap()
            .split("\n\n")
            .next()
            .unwrap();
        assert_eq!(
            icu,
            "    Licence: Unicode-3.0\n    Source: https://icu.unicode.org\n    Built into Skia. \
             ICU is part of this app. Its licence is Unicode-3.0 according to ICU's published \
             licence; its text is not included in this version of Div yet. It is in the file \
             LICENSE of ICU 74.2's release, \
             https://github.com/unicode-org/icu/releases/tag/release-74-2."
        );
        assert!(!file.contains("was not found"));
        if std::env::var_os("DIV_NOTICES_PRINT").is_some() {
            println!("{file}");
        }
    }

    #[test]
    fn a_text_several_components_share_is_written_once() {
        let text = |file: &str, body: &str| Text {
            file: file.to_owned(),
            body: body.to_owned(),
        };
        let named = |name: &str, texts: Vec<Text>| Component {
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            licence: Some("MIT".to_owned()),
            texts,
            ..Component::default()
        };
        let file = render(
            "notes",
            "0.1.0",
            &[
                named("a", vec![text("LICENSE", "shared  \r\ntext\r\n")]),
                named(
                    "b",
                    vec![text("COPYING", "shared\ntext"), text("NOTICE", "b")],
                ),
                named("c", Vec::new()),
            ],
        );
        assert!(file.starts_with("Third-party notices for notes 0.1.0\n"));
        assert_eq!(file.matches("shared\ntext\n").count(), 1);
        assert!(
            file.contains("b 1.0.0\n    Licence: MIT\n    Texts: 1, 2\n"),
            "{file}"
        );
        assert!(
            file.contains("Text 1\n  a 1.0.0 (LICENSE)\n  b 1.0.0 (COPYING)\n"),
            "{file}"
        );
        assert!(file.contains(
            "c 1.0.0\n    Licence: MIT\n    Its licence text was not found when the app was built.\n"
        ));
    }

    #[test]
    fn the_toolchains_page_becomes_text() {
        assert_eq!(
            plain_text(
                "<html><head><title>T</title></head><body class=\"x\">\n\n\n<p><b>By:</b> A &#60;a@b&#62;</p>\n\n\n\
                 <pre>  one\n    two &amp;lt; three</pre>\n</body></html>"
            ),
            "By: A <a@b>\n\n  one\n    two &lt; three\n"
        );
        let library = standard_library().unwrap();
        assert!(!library.texts.is_empty());
        assert!(library.texts.iter().all(|text| !text.body.contains("</")));
    }

    /// The components gallery uses every kind of material Div ships, and all
    /// features add what a desktop app needs on this system.
    #[test]
    fn a_real_app_gets_the_text_of_every_package() {
        let manifest = repository().join("examples/rust/components-gallery/Cargo.toml");
        let metadata = crate::cargo::metadata(&manifest, &["--locked", "--all-features"]).unwrap();
        let found = packages(&metadata, &manifest, None).unwrap();
        let bare: Vec<_> = found
            .iter()
            .filter(|component| component.texts.is_empty())
            .map(|component| &component.name)
            .collect();
        assert!(bare.is_empty(), "no licence text: {bare:?}");
        let get = |name: &str| {
            found
                .iter()
                .find(|component| component.name == name)
                .unwrap_or_else(|| panic!("{name} is not listed"))
        };
        for name in ["divui", "div-engine", "div-platform"] {
            let files = files(get(name));
            assert!(
                files.contains(&"LICENSE") && files.contains(&"NOTICE"),
                "{name}: {files:?}"
            );
        }
        let components = files(get("div-components"));
        for file in [
            "THIRD_PARTY.md",
            "assets/fonts/geist/OFL.txt",
            "assets/fonts/inter/OFL.txt",
            "assets/icons/lucide/LICENSE",
            "licences/LICENSE-radix-ui.txt",
            "licences/LICENSE-shadcn-ui.md",
            "licences/LICENSE-tailwindcss.txt",
        ] {
            assert!(components.contains(&file), "{file}: {components:?}");
        }
        let text = files(get("div-text"));
        assert!(text.contains(&"fonts/LICENSE-OFL-1.1.txt"), "{text:?}");
        assert!(
            text.contains(&"licences/LICENSE-hyph-en-us.txt"),
            "{text:?}"
        );
        assert!(files(get("skia-safe")).contains(&"LICENSE"));
        assert!(found
            .iter()
            .all(|component| component.name != "components-gallery"));
    }
}
