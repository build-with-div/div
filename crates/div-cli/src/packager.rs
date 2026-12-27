//! Checks of the configuration for cargo-packager that Div shows: the block in
//! the default template, which is commented out, and the guide "Ship your app".
//!
//! `div` neither runs nor needs cargo-packager. These tests read the
//! configuration as Cargo does and compare every key with the ones that
//! cargo-packager 0.11.8 documents:
//! <https://docs.rs/cargo-packager/0.11.8/cargo_packager/config/struct.Config.html>.

use std::fs;

use serde_json::Value;

use crate::{cargo, template};

const TEMPLATE: &str = include_str!("../templates/default/Cargo.toml.tmpl");
const GUIDE: &str = include_str!("../../../site/src/content/docs/docs/guides/ship-your-app.mdx");

/// The keys of a table and what they hold, as the documentation of 0.11.8 has
/// them, for the tables that Div writes about.
const TABLES: &[(&str, &[(&str, Kind)])] = &[
    (
        "",
        &[
            ("product-name", Kind::Text),
            ("version", Kind::Text),
            ("identifier", Kind::Text),
            ("before-packaging-command", Kind::Text),
            ("binaries-dir", Kind::Text),
            ("binaries", Kind::Tables(&["path", "main"])),
            ("out-dir", Kind::Text),
            ("formats", Kind::Texts),
            ("icons", Kind::Texts),
            ("resources", Kind::Tables(&["src", "target"])),
            ("description", Kind::Text),
            ("homepage", Kind::Text),
            ("authors", Kind::Texts),
            ("publisher", Kind::Text),
            ("license-file", Kind::Text),
            ("copyright", Kind::Text),
            ("category", Kind::Text),
            ("windows", Kind::Table),
            ("nsis", Kind::Table),
            ("wix", Kind::Table),
            ("deb", Kind::Table),
            ("appimage", Kind::Table),
        ],
    ),
    (
        "windows",
        &[
            ("digest-algorithm", Kind::Text),
            ("certificate-thumbprint", Kind::Text),
            ("tsp", Kind::Flag),
            ("timestamp-url", Kind::Text),
            ("allow-downgrades", Kind::Flag),
            ("sign-command", Kind::Text),
        ],
    ),
    (
        "nsis",
        &[
            ("compression", Kind::Text),
            ("preinstall-section", Kind::Text),
            ("installer-icon", Kind::Text),
            ("install-mode", Kind::Text),
            ("languages", Kind::Texts),
            ("appdata-paths", Kind::Texts),
        ],
    ),
    ("wix", &[("languages", Kind::Texts)]),
    (
        "deb",
        &[
            ("depends", Kind::Texts),
            ("desktop-template", Kind::Text),
            ("section", Kind::Text),
            ("files", Kind::Map),
            ("package-name", Kind::Text),
        ],
    ),
    (
        "appimage",
        &[
            ("libs", Kind::Texts),
            ("files", Kind::Map),
            ("excluded-libs", Kind::Texts),
        ],
    ),
];

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Texts,
    Flag,
    /// One of the tables in `TABLES`.
    Table,
    /// Names and values that the author chooses.
    Map,
    /// An array of tables with these keys.
    Tables(&'static [&'static str]),
}

/// What is wrong with the `[package.metadata.packager]` table `config`.
fn problems(config: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let mut check = |name: &str, table: &Value| {
        let Some((_, keys)) = TABLES.iter().find(|(known, _)| *known == name) else {
            return;
        };
        for (key, value) in table.as_object().into_iter().flatten() {
            let texts = |value: &Value| {
                value
                    .as_array()
                    .is_some_and(|values| values.iter().all(Value::is_string))
            };
            let fits = match keys.iter().find(|(known, _)| known == key) {
                None => {
                    problems.push(format!("[{name}] has no key `{key}`"));
                    continue;
                }
                Some((_, Kind::Text)) => value.is_string(),
                Some((_, Kind::Texts)) => texts(value),
                Some((_, Kind::Flag)) => value.is_boolean(),
                Some((_, Kind::Table)) => value.is_object(),
                Some((_, Kind::Map)) => value
                    .as_object()
                    .is_some_and(|map| map.values().all(Value::is_string)),
                Some((_, Kind::Tables(known))) => value.as_array().is_some_and(|tables| {
                    tables.iter().all(|table| {
                        table
                            .as_object()
                            .is_some_and(|table| table.keys().all(|key| known.contains(&&**key)))
                    })
                }),
            };
            if !fits {
                problems.push(format!("[{name}] `{key}` cannot be {value}"));
            }
        }
    };
    check("", config);
    for (name, _) in &TABLES[1..] {
        check(name, &config[*name]);
    }
    // "This string must contain only alphanumeric characters (A-Z, a-z, and
    // 0-9), hyphens (-), and periods (.)."
    if let Some(id) = config["identifier"].as_str() {
        if !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
        {
            problems.push(format!("the identifier cannot be {id}"));
        }
    }
    problems
}

/// The configuration block of the template without its comment signs.
fn enabled(manifest: &str) -> String {
    let mut inside = false;
    let mut enabled = String::new();
    for line in manifest.lines() {
        inside = (inside && !line.is_empty()) || line == "# [package.metadata.packager]";
        let line = match inside {
            true => line
                .strip_prefix("# ")
                .or_else(|| line.strip_prefix('#'))
                .expect("every line of the block is a comment"),
            false => line,
        };
        enabled.push_str(line);
        enabled.push('\n');
    }
    enabled
}

/// `[package.metadata]` of a manifest, and the app as `div build` reads it.
fn read(name: &str, manifest: &str) -> (Value, cargo::App) {
    let folder = std::env::temp_dir().join(format!("div-packager-{name}-{}", std::process::id()));
    fs::create_dir_all(folder.join("src")).unwrap();
    let path = folder.join("Cargo.toml");
    fs::write(&path, manifest).unwrap();
    fs::write(folder.join("src/main.rs"), "fn main() {}\n").unwrap();
    // Cargo also reads the manifest of the framework, which the sample values
    // put into the folder `x`.
    fs::create_dir_all(folder.join("x/src")).unwrap();
    let framework = "[package]\nname = \"divui\"\nversion = \"0.0.0\"\nedition = \"2021\"\n";
    fs::write(folder.join("x/Cargo.toml"), framework).unwrap();
    fs::write(folder.join("x/src/lib.rs"), "").unwrap();
    let output = cargo::command()
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(&path)
        .output()
        .unwrap();
    let app = cargo::app(Some(&path));
    fs::remove_dir_all(&folder).unwrap();
    assert!(
        output.status.success(),
        "{}\n{manifest}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    (metadata["packages"][0]["metadata"].clone(), app.unwrap())
}

fn rendered() -> String {
    template::render(TEMPLATE, &crate::new::sample_values()).unwrap()
}

#[test]
fn the_template_configures_no_installer() {
    let (metadata, _) = read("off", &rendered());
    assert!(metadata["div"].is_object());
    assert!(metadata["packager"].is_null());
}

#[test]
fn the_templates_block_is_a_valid_configuration_of_this_app() {
    let (metadata, app) = read("on", &enabled(&rendered()));
    let config = &metadata["packager"];
    assert_eq!(problems(config), Vec::<String>::new());

    // It names this app as `div build` does.
    assert_eq!(config["identifier"].as_str(), app.id.as_deref());
    assert_eq!(config["product-name"].as_str(), app.title.as_deref());
    assert_eq!(config["binaries"][0]["path"], app.bins[0].as_str());

    // `div build` writes into the folder that the packager reads.
    let command = config["before-packaging-command"].as_str().unwrap();
    let arguments = command.split(' ').skip(1).map(Into::into);
    let Ok(crate::args::Command::Build(options)) = crate::args::parse(arguments) else {
        panic!("{command}");
    };
    let folder = format!("dist/{}", options.folder.unwrap());
    assert_eq!(config["binaries-dir"], folder.as_str());
    assert_eq!(
        config["resources"][0]["src"],
        format!("{folder}/{}", crate::notices::FILE).as_str()
    );
    let id = app.id.unwrap();
    assert_eq!(
        config["nsis"]["installer-icon"],
        format!("{folder}/{id}.ico").as_str()
    );
    assert_ne!(config["out-dir"], config["binaries-dir"]);
}

/// The packager's configuration in every TOML example of the guide that has
/// one, and the example.
fn guide_examples(name: &str) -> Vec<(Value, &'static str)> {
    let mut examples = Vec::new();
    for example in GUIDE.split("\n```toml").skip(1) {
        let (_, example) = example.split_once('\n').unwrap();
        let (example, _) = example.split_once("\n```").unwrap();
        if !example.contains("[package.metadata.packager") {
            continue;
        }
        let manifest = format!(
            "[package]\nname = \"notes\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n{example}\n"
        );
        let (metadata, _) = read(&format!("{name}-{}", examples.len()), &manifest);
        examples.push((metadata["packager"].clone(), example));
    }
    assert!(examples.len() >= 5, "{} examples found", examples.len());
    examples
}

#[test]
fn the_guides_examples_are_valid_configuration() {
    for (config, example) in guide_examples("guide") {
        assert!(config.is_object(), "{example}");
        assert_eq!(problems(&config), Vec::<String>::new(), "{example}");
    }
}

/// The deb packages of the template and the guide ask for the packages that
/// the release tool knows from the libraries in Div's own Linux programs.
#[test]
fn deb_packages_need_what_divs_own_programs_need() {
    let tool = include_str!("../../../tools/release/package_demos.py");
    let (_, table) = tool.split_once("\nLINUX_LIBRARIES = {\n").unwrap();
    let (table, _) = table.split_once("\n}").unwrap();
    let mut known: Vec<_> = table
        .lines()
        .map(|line| line.split('"').nth(3).unwrap())
        .collect();
    known.sort_unstable();
    known.dedup();

    let (template, _) = read("deb", &enabled(&rendered()));
    let mut lists = vec![template["packager"]["deb"]["depends"].clone()];
    lists.extend(
        guide_examples("guide-deb")
            .into_iter()
            .map(|(config, _)| config["deb"]["depends"].clone())
            .filter(Value::is_array),
    );
    assert_eq!(
        lists.len(),
        2,
        "one list in the template and one in the guide"
    );
    for list in lists {
        let mut packages: Vec<_> = list.as_array().unwrap().iter().collect();
        packages.sort_unstable_by_key(|package| package.as_str());
        assert_eq!(packages, known);
    }
}

#[test]
fn a_wrong_key_value_or_identifier_is_found() {
    let config = serde_json::json!({
        "productName": "Notes",
        "icons": "assets/icon.png",
        "identifier": "com.example.my_app",
        "binaries": [{ "name": "notes" }],
        "nsis": { "icon": "a.ico" },
    });
    let problems = problems(&config);
    assert_eq!(problems.len(), 5, "{problems:?}");
}
