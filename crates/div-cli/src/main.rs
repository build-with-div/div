//! `div`: create, run and build Div desktop apps.
//!
//! See `docs/alpha/rfcs/0002-cli-and-app-layout.md` for the design.

mod archive;
mod args;
mod arm;
mod cargo;
mod dev;
mod doctor;
mod host;
mod icon;
mod live_css;
mod new;
mod notices;
#[cfg(test)]
mod packager;
mod path_length;
mod release;
mod runtime;
mod sha256;
mod skia;
mod skia_route;
mod template;
mod watch;
mod xcode;

use std::process::ExitCode;

use args::Command;

fn main() -> ExitCode {
    let command = match args::parse(std::env::args_os().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("div: {message}\n\nRun `div --help` for the commands and their options.");
            return ExitCode::from(2);
        }
    };
    let result = match command {
        Command::Help => {
            println!("{}", args::USAGE);
            Ok(())
        }
        Command::CommandHelp(usage) => {
            println!("{usage}");
            Ok(())
        }
        Command::Version => {
            match template::FRAMEWORK_COMMIT {
                Some(commit) => println!("div {} ({commit})", env!("CARGO_PKG_VERSION")),
                None => println!("div {}", env!("CARGO_PKG_VERSION")),
            }
            Ok(())
        }
        Command::New(options) => new::run(&options),
        Command::Dev(options) => dev::run(&options),
        Command::Build(options) => release::run(&options),
        Command::Skia(options) => skia_route::run(options.manifest_path.as_deref()),
        Command::Doctor => doctor::run(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("div: {message}");
            ExitCode::FAILURE
        }
    }
}

/// CLI errors are messages for a person; each carries its own context.
pub type Result<T> = std::result::Result<T, String>;
