//! Records the commit the CLI is built from, as `DIV_CLI_COMMIT`: `div new`
//! pins new projects to it. Without Git, or outside a checkout of this
//! repository, there is none, unless the environment names one.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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

/// What `git` prints in this package's folder, or `None` if it fails.
fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}
