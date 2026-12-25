//! The `ninja` that `tools/ci/skia_ninja.py install` puts first on PATH.
//!
//! Cargo build scripts start `ninja` by name, and on Windows only an `.exe`
//! is found that way. This runs the command line that `install` compiled in,
//! followed by ninja's own arguments, and exits with its status.

use std::process::{exit, Command};

fn main() {
    let mut words = env!("SKIA_NINJA_COMMAND_LINE").split('\n');
    let program = words.next().unwrap_or_default();
    let status = Command::new(program)
        .args(words)
        .args(std::env::args_os().skip(1))
        .status();
    match status {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("skia_ninja: cannot run {program}: {error}");
            exit(1);
        }
    }
}
