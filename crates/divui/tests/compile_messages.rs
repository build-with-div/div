//! What the compiler prints for common mistakes in `view!`, `style!`, `css!`,
//! `stylesheet!` and component props.
//!
//! Each file of `compile_messages/` is given to `rustc`. A comment
//! `//~ ERROR text` says that an error with this text is reported on its
//! line; an error without such a comment fails the test, so a mistake cannot
//! start to cause a second, confusing message unseen.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

// Never part of this test's build: the declarations let rustfmt find the files.
#[cfg(any())]
#[path = "compile_messages"]
mod cases {
    mod components;
    mod css;
    mod names;
    mod right;
    mod view;
}

/// Cargo puts test binaries and libraries together in deps, or gives
/// each compilation its own `build/<package>/<hash>/out` directory.
fn dependency_folders(folder: &Path) -> Vec<PathBuf> {
    fn subfolders(path: PathBuf) -> impl Iterator<Item = PathBuf> {
        std::fs::read_dir(path)
            .expect("Cargo build directory")
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
    }
    let Some(build) = folder
        .ancestors()
        .nth(3)
        .filter(|dir| folder.ends_with("out") && dir.ends_with("build"))
    else {
        return vec![folder.to_owned()];
    };
    subfolders(build.to_owned())
        .flat_map(subfolders)
        .map(|unit| unit.join("out"))
        .filter(|path| path.is_dir())
        .collect()
}

/// The builds of `div` in this profile, newest first.
fn libraries(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = folders
        .iter()
        .flat_map(|folder| std::fs::read_dir(folder).expect("Cargo output directory"))
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if !name.starts_with("libdiv-") || !name.ends_with(".rlib") {
                return None;
            }
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    found.sort_by(|(left, _), (right, _)| right.cmp(left));
    found.into_iter().map(|(_, path)| path).collect()
}

/// Whether `file` compiles against `library`, and what the compiler prints:
/// one line for each error in the `short` form, with the notes in `human`.
fn compile(file: &Path, library: &Path, form: &str, search: &Path) -> (bool, String) {
    let mut library_argument = std::ffi::OsString::from("div=");
    library_argument.push(library);
    let mut dependencies = std::ffi::OsString::from("@");
    dependencies.push(search);
    let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "compile_messages-{}.rmeta",
        file.file_stem().unwrap().to_string_lossy()
    ));
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let result = Command::new(rustc)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["--edition=2021", "--crate-type=bin", "--emit=metadata"])
        .args(["--color=never", "-Awarnings"])
        .arg(format!("--error-format={form}"))
        .arg("--extern")
        .arg(library_argument)
        .arg(dependencies)
        .arg("-o")
        .arg(output)
        .arg(file)
        .output()
        .expect("rustc runs");
    (
        result.status.success(),
        String::from_utf8_lossy(&result.stderr).into_owned(),
    )
}

/// `path:line:column: error[code]: message` as the line and the message.
fn error_line(printed: &str) -> Option<(usize, &str)> {
    let (place, message) = printed.split_once(": error")?;
    let mut parts = place.rsplit(':');
    let _column = parts.next()?;
    Some((parts.next()?.parse().ok()?, message))
}

#[test]
fn common_mistakes_have_clear_messages() {
    let folder = std::env::current_exe().expect("the path of this test");
    let folder = folder.parent().expect("the folder of this test");
    let folders = dependency_folders(folder);
    // One argument per line keeps hundreds of -L paths under the Windows
    // command line limit, including paths containing spaces.
    let search = Path::new(env!("CARGO_TARGET_TMPDIR")).join("compile_messages.rsp");
    let arguments: String = folders
        .iter()
        .map(|path| format!("-Ldependency={}\n", path.display()))
        .collect();
    std::fs::write(&search, arguments).unwrap();
    let compile = |file: &Path, library: &Path, form: &str| compile(file, library, form, &search);
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compile_messages");
    let mut printed = String::new();
    let library = libraries(&folders)
        .into_iter()
        .find(|library| {
            let (compiles, text) = compile(&cases.join("right.rs"), library, "short");
            printed.push_str(&text);
            compiles
        })
        .unwrap_or_else(|| panic!("right.rs does not compile:\n{printed}"));

    let mut problems = Vec::new();
    for name in ["view", "css", "components", "names"] {
        let file = cases.join(format!("{name}.rs"));
        let source = std::fs::read_to_string(&file).expect("the case");
        let (compiles, printed) = compile(&file, &library, "short");
        if std::env::var_os("DIV_PRINT_MESSAGES").is_some() {
            println!("{printed}");
        }
        assert!(!compiles, "{name}.rs compiles");
        let errors: Vec<(usize, &str)> = printed.lines().filter_map(error_line).collect();
        let mut expected = Vec::new();
        for (index, line) in source.lines().enumerate() {
            for text in line.split("//~ ERROR ").skip(1) {
                expected.push((index + 1, text.trim()));
            }
        }
        for (line, text) in &expected {
            if !errors
                .iter()
                .any(|(place, message)| place == line && message.contains(text))
            {
                problems.push(format!("{name}.rs:{line}: no error says: {text}"));
            }
        }
        for (line, message) in &errors {
            if !expected
                .iter()
                .any(|(place, text)| place == line && message.contains(text))
            {
                problems.push(format!("{name}.rs:{line}: unexpected error{message}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // What to write instead of a signal, a closure or a value without text.
    let (_, printed) = compile(&cases.join("components.rs"), &library, "human");
    std::fs::remove_file(search).unwrap();
    let printed = printed.split_whitespace().collect::<Vec<_>>().join(" ");
    for advice in ["as in `{count.get()}`", r#"as in `{format!("{value:?}")}`"#] {
        assert!(
            printed.contains(advice),
            "no note says: {advice}\n{printed}"
        );
    }
}
