//! Replays the seeds of `targets.txt` without libFuzzer, and checks that the
//! list, the dictionaries and `Cargo.toml` agree.

use std::fs;
use std::path::{Path, PathBuf};

pub struct Listed {
    pub name: String,
    pub longest: usize,
    pub dictionary: String,
    folders: Vec<PathBuf>,
}

impl Listed {
    pub fn seeds(&self) -> Vec<PathBuf> {
        let mut seeds: Vec<_> = self
            .folders
            .iter()
            .flat_map(|folder| fs::read_dir(folder).unwrap())
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect();
        seeds.sort();
        seeds
    }
}

pub fn fuzz() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

pub fn listed() -> Vec<Listed> {
    fs::read_to_string(fuzz().join("targets.txt"))
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut words = line.split(' ').map(str::to_owned);
            Listed {
                name: words.next().unwrap(),
                longest: words.next().unwrap().parse().unwrap(),
                dictionary: words.next().unwrap(),
                folders: words
                    .filter(|folder| folder != "-")
                    .map(|folder| fuzz().join("..").join(folder))
                    .collect(),
            }
        })
        .collect()
}

fn replay(name: &str) {
    let target = listed()
        .into_iter()
        .find(|target| target.name == name)
        .unwrap();
    let run = crate::target(name).unwrap();
    let seeds = target.seeds();
    assert!(!seeds.is_empty(), "{name} has no seeds");
    for seed in seeds {
        println!("{}", seed.display());
        let bytes = fs::read(&seed).unwrap();
        // libFuzzer reads no more of a seed than this.
        let bytes = &bytes[..bytes.len().min(target.longest)];
        run(bytes);
        run(&bytes[..bytes.len() / 2]);
    }
    run(&[]);
}

macro_rules! replays {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            replay(stringify!($name));
        })*
        const REPLAYED: &[&str] = &[$(stringify!($name)),*];
    };
}

replays! {
    colors_and_gradients css_values dom_layout ffi_calls font_files html_elements
    image_files selectors stylesheets svg_files svg_path_data svg_tree
    text_editing
}

#[test]
fn every_target_is_listed_and_replayed() {
    let manifest = fs::read_to_string(fuzz().join("Cargo.toml")).unwrap();
    let mut built: Vec<_> = manifest
        .split("[[bin]]")
        .skip(1)
        .map(|bin| {
            let name = bin.split_once("name = \"").unwrap().1;
            name.split_once('"').unwrap().0.to_owned()
        })
        .collect();
    built.sort();
    let listed = listed();
    let mut names: Vec<_> = listed.iter().map(|target| target.name.clone()).collect();
    names.sort();
    assert_eq!(built, names);
    for target in listed {
        let replayed = REPLAYED.contains(&target.name.as_str());
        assert_eq!(replayed, crate::target(&target.name).is_some());
        assert_eq!(replayed, !target.folders.is_empty(), "{}", target.name);
        if target.dictionary != "-" {
            let path = fuzz().join(format!("dictionaries/{}.dict", target.dictionary));
            for line in fs::read_to_string(path).unwrap().lines() {
                let entry = line.len() > 2 && line.starts_with('"') && line.ends_with('"');
                assert!(line.starts_with('#') || entry, "{line}");
            }
        }
    }
}
