//! Records the commit the CLI is built from, as `DIV_CLI_COMMIT`: `div new`
//! pins new projects to it. Without Git, or outside a checkout of this
//! repository, there is none, unless the environment names one.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Only workspace builds embed checkout files. Cargo extracts a package
    // into div-cli-<version>, sometimes inside an unrelated Git repository.
    println!("cargo:rustc-check-cfg=cfg(div_checkout)");
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR").unwrap();
    if !Path::new(&manifest).ends_with("crates/div-cli")
        || !Path::new("../../crates/divui/Cargo.toml").is_file()
    {
        return;
    }
    // The registry export keeps the workspace layout so Cargo can package
    // every crate together. Its CLI must already use the packaged lock.
    if Path::new("../../.div-registry-stage").is_file() {
        println!("cargo:rerun-if-changed=../../.div-registry-stage");
        return;
    }
    println!("cargo:rustc-cfg=div_checkout");
    println!("cargo:rerun-if-env-changed=DIV_CLI_COMMIT");
    if std::env::var_os("DIV_CLI_COMMIT").is_some() {
        return;
    }
    // Another repository may contain a copy of these sources: its commits
    // aren't Div's.
    if git(&["rev-parse", "--show-prefix"]).as_deref() != Some("crates/div-cli/") {
        return;
    }
    let Some(commit) = git(&["rev-parse", "--verify", "HEAD"]) else {
        return;
    };
    println!("cargo:rustc-env=DIV_CLI_COMMIT={commit}");
    // `cargo install --git` builds in Cargo's own folder of checkouts, and
    // Cargo never looks for changes there. With one target folder for all
    // builds, the next commit's CLI would keep this commit. A missing file
    // elsewhere makes the script run in each build.
    if is_cargo_checkout(Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())) {
        let missing = Path::new(&std::env::var("OUT_DIR").unwrap()).join("run-again");
        println!("cargo:rerun-if-changed={}", missing.display());
        return;
    }
    // `HEAD` changes with the branch, its log with every commit. Cargo
    // builds again each time if a file it is told about is missing.
    for name in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            if Path::new(&path).is_file() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
}

/// Whether a package lies in `$CARGO_HOME/git/checkouts`.
fn is_cargo_checkout(package: &Path) -> bool {
    let parts: Vec<_> = package.components().map(|part| part.as_os_str()).collect();
    parts
        .windows(2)
        .any(|pair| pair[0] == "git" && pair[1] == "checkouts")
}

/// What `git` prints in this package's folder, or `None` if it fails.
fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}
