//! Command-line parsing. The grammar is small enough that a hand-written
//! parser costs less than a dependency.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: div <command> [options]

Commands:
  new <name>   Create a new app in ./<name>
      --template <name>        default (menu, dialog, HTTP, UI tests), minimal
                               or shadcn (components, light and dark)
      --framework-path <dir>   Use a local Div checkout
      --path <dir>             Directory to create (default: ./<name>)
  dev          Build and run the app, then rebuild and restart it on save
      --release                Use the release profile
      --bin <name>             Binary to run when the package has several
      --manifest-path <file>   Cargo.toml of the app (default: ./Cargo.toml)
      -- <args>...             Arguments passed to the app
  build        Build a release binary and copy it with assets to dist/
      --debug                  Use the dev profile
      --locked                 Require Cargo.lock to be up to date
      --out <dir>              Output directory (default: <app>/dist)
      --folder <name>          Folder to make in it, with the same name every time
      --bin <name>             Binary to package when the package has several
      --manifest-path <file>   Cargo.toml of the app (default: ./Cargo.toml)
      --allow-incomplete-notices
                               Warn instead of failing when a licence text is missing
  skia         Get the app's Skia ready for plain `cargo` commands
      --manifest-path <file>   Cargo.toml of the app (default: ./Cargo.toml)
  doctor       Check the tools and settings a first build needs

  -h, --help     Print this help
  -V, --version  Print the version

Run `div <command> --help` for one command.";

pub const NEW_USAGE: &str = "\
Usage: div new <name> [options]

Create a new app in ./<name>. Then run `cd <name>` and `div dev`.

  --template <name>        default (menu, dialog, HTTP, UI tests), minimal
                           or shadcn (components, light and dark)
  --framework-path <dir>   Use a local Div checkout
  --path <dir>             Directory to create (default: ./<name>)";

pub const DEV_USAGE: &str = "\
Usage: div dev [options] [-- <args>...]

Build and run the app, then rebuild and restart it when a file changes. A
changed CSS file shows in the running app without either.

  --release                Use the release profile
  --bin <name>             Binary to run when the package has several
  --manifest-path <file>   Cargo.toml of the app (default: ./Cargo.toml)
  -- <args>...             Arguments passed to the app";

pub const BUILD_USAGE: &str = "\
Usage: div build [options]

Build a release binary and copy it with the assets to dist/. The `icon` in
[package.metadata.div], a square PNG or an ICO file, becomes the file's icon.
THIRD-PARTY-NOTICES.txt beside it holds the licences of the code in the app.
On macOS dist/ gets an .app folder with all of these, signed for this Mac only.

  --debug                  Use the dev profile
  --features <list>        Features of the app to turn on, as Cargo takes them
  --locked                 Require Cargo.lock to be up to date
  --out <dir>              Output directory (default: <app>/dist)
  --folder <name>          Folder to make in the output directory (default:
                           <name>-<version>-<os>-<arch>)
  --bin <name>             Binary to package when the package has several
  --manifest-path <file>   Cargo.toml of the app (default: ./Cargo.toml)
  --allow-incomplete-notices
                           Warn instead of failing when a licence text is
                           missing from THIRD-PARTY-NOTICES.txt";

pub const SKIA_USAGE: &str = "\
Usage: div skia [options]

Get the app's Skia ready, as `div dev` and `div build` do before they build:
download and check the finished one that fits this system, or set the app's
.cargo/config.toml to compile Skia from source, and say why. Run it once after
you cloned a project, if you then use plain `cargo` commands.

  --init                   Create missing Skia settings for an existing Div app
  --manifest-path <file>   Cargo.toml of the app (default: ./Cargo.toml)";

pub const DOCTOR_USAGE: &str = "\
Usage: div doctor

Check the tools and settings the first build needs and print how to fix what
is missing. Warnings do not fail the command. Nothing is changed.";

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    /// `div <command> --help`, with that command's text.
    Usage(&'static str),
    Version,
    New(NewOptions),
    Dev(DevOptions),
    Build(BuildOptions),
    Skia(SkiaOptions),
    Doctor,
}

#[derive(Debug, PartialEq)]
pub struct NewOptions {
    pub name: String,
    pub template: String,
    pub framework_path: Option<PathBuf>,
    pub path: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Default)]
pub struct DevOptions {
    pub release: bool,
    pub bin: Option<String>,
    pub manifest_path: Option<PathBuf>,
    pub app_args: Vec<OsString>,
}

#[derive(Debug, PartialEq, Default)]
pub struct BuildOptions {
    pub debug: bool,
    pub features: Option<String>,
    pub locked: bool,
    pub out: Option<PathBuf>,
    pub folder: Option<String>,
    pub bin: Option<String>,
    pub manifest_path: Option<PathBuf>,
    pub allow_incomplete_notices: bool,
}

#[derive(Debug, PartialEq, Default)]
pub struct SkiaOptions {
    pub init: bool,
    pub manifest_path: Option<PathBuf>,
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let Some(command) = args.next() else {
        return Ok(Command::Help);
    };
    match text(&command)? {
        "-h" | "--help" | "help" => Ok(Command::Help),
        "-V" | "--version" => Ok(Command::Version),
        "new" => parse_new(args),
        "dev" => parse_dev(args),
        "build" => parse_build(args),
        "skia" => parse_skia(args),
        "doctor" => match args.next() {
            None => Ok(Command::Doctor),
            Some(help) if help == "-h" || help == "--help" => Ok(Command::Usage(DOCTOR_USAGE)),
            Some(extra) => Err(format!("unexpected argument {extra:?} for doctor")),
        },
        other => Err(match instead_of(other) {
            Some(instead) => format!("there is no command `{other}`: {instead}"),
            None => format!("unknown command `{other}`"),
        }),
    }
}

/// What does the job of a command that other tools have and `div` has not.
fn instead_of(command: &str) -> Option<&'static str> {
    Some(match command {
        "run" | "start" | "serve" | "watch" => {
            "`div dev` runs the app and builds it again when you save, `cargo run` runs it once"
        }
        "test" => "`cargo test` runs the app's tests",
        "init" | "create" => "`div new <name>` creates an app in a new folder",
        "add" | "install" => {
            "`cargo add <crate>` adds a crate; the shadcn/ui components are the crate \
             `div-components`, which `div new <name> --template shadcn` starts with"
        }
        "package" | "bundle" | "release" | "publish" => {
            "`div build` makes the folder you ship, in `dist/`"
        }
        "clean" => "`cargo clean` deletes the app's build output",
        "check" => "`cargo check` checks the app's code, `div doctor` the tools",
        _ => return None,
    })
}

fn parse_new(mut args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut name = None;
    let mut template = None;
    let mut framework_path = None;
    let mut path = None;
    while let Some(arg) = args.next() {
        match text(&arg)? {
            "--template" => template = Some(value(&mut args, "--template")?),
            "--framework-path" => {
                framework_path = Some(PathBuf::from(os_value(&mut args, "--framework-path")?))
            }
            "--path" => path = Some(PathBuf::from(os_value(&mut args, "--path")?)),
            "-h" | "--help" => return Ok(Command::Usage(NEW_USAGE)),
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option `{flag}` for new"))
            }
            positional if name.is_none() => name = Some(positional.to_owned()),
            extra => return Err(format!("unexpected argument `{extra}` for new")),
        }
    }
    let name = name.ok_or("new needs an app name: div new <name>")?;
    Ok(Command::New(NewOptions {
        name,
        template: template.unwrap_or_else(|| "default".to_owned()),
        framework_path,
        path,
    }))
}

fn parse_dev(mut args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut options = DevOptions::default();
    while let Some(arg) = args.next() {
        match text(&arg)? {
            "--release" => options.release = true,
            "--bin" => options.bin = Some(value(&mut args, "--bin")?),
            "--manifest-path" => {
                options.manifest_path = Some(PathBuf::from(os_value(&mut args, "--manifest-path")?))
            }
            "--" => {
                options.app_args.extend(args);
                break;
            }
            "-h" | "--help" => return Ok(Command::Usage(DEV_USAGE)),
            other => return Err(format!("unexpected argument `{other}` for dev")),
        }
    }
    Ok(Command::Dev(options))
}

fn parse_build(mut args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut options = BuildOptions::default();
    while let Some(arg) = args.next() {
        match text(&arg)? {
            "--debug" => options.debug = true,
            "--features" => options.features = Some(value(&mut args, "--features")?),
            "--locked" => options.locked = true,
            "--allow-incomplete-notices" => options.allow_incomplete_notices = true,
            "--out" => options.out = Some(PathBuf::from(os_value(&mut args, "--out")?)),
            "--folder" => options.folder = Some(value(&mut args, "--folder")?),
            "--bin" => options.bin = Some(value(&mut args, "--bin")?),
            "--manifest-path" => {
                options.manifest_path = Some(PathBuf::from(os_value(&mut args, "--manifest-path")?))
            }
            "-h" | "--help" => return Ok(Command::Usage(BUILD_USAGE)),
            other => return Err(format!("unexpected argument `{other}` for build")),
        }
    }
    Ok(Command::Build(options))
}

fn parse_skia(mut args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut options = SkiaOptions::default();
    while let Some(arg) = args.next() {
        match text(&arg)? {
            "--manifest-path" => {
                options.manifest_path = Some(PathBuf::from(os_value(&mut args, "--manifest-path")?))
            }
            "--init" => options.init = true,
            "-h" | "--help" => return Ok(Command::Usage(SKIA_USAGE)),
            other => return Err(format!("unexpected argument `{other}` for skia")),
        }
    }
    Ok(Command::Skia(options))
}

fn text(arg: &OsStr) -> Result<&str, String> {
    arg.to_str()
        .ok_or_else(|| format!("argument {arg:?} is not valid Unicode"))
}

fn os_value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<OsString, String> {
    args.next().ok_or_else(|| format!("{flag} needs a value"))
}

fn value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<String, String> {
    let value = os_value(args, flag)?;
    text(&value).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn creating_an_existing_apps_config_is_explicit() {
        assert_eq!(
            parse_str(&["skia"]),
            Ok(Command::Skia(SkiaOptions::default()))
        );
        assert_eq!(
            parse_str(&["skia", "--manifest-path", "app/Cargo.toml", "--init"]),
            Ok(Command::Skia(SkiaOptions {
                init: true,
                manifest_path: Some("app/Cargo.toml".into()),
            }))
        );
    }

    #[test]
    fn no_arguments_and_help_flags_print_usage() {
        assert_eq!(parse_str(&[]), Ok(Command::Help));
        assert_eq!(parse_str(&["--help"]), Ok(Command::Help));
        assert_eq!(parse_str(&["new", "-h"]), Ok(Command::Usage(NEW_USAGE)));
        assert_eq!(
            parse_str(&["build", "--help"]),
            Ok(Command::Usage(BUILD_USAGE))
        );
        assert_eq!(
            parse_str(&["doctor", "-h"]),
            Ok(Command::Usage(DOCTOR_USAGE))
        );
        assert_eq!(parse_str(&["-V"]), Ok(Command::Version));
    }

    #[test]
    fn new_takes_a_name_and_options_in_any_order() {
        assert_eq!(
            parse_str(&[
                "new",
                "--framework-path",
                "../open-ui",
                "notes",
                "--template",
                "minimal"
            ]),
            Ok(Command::New(NewOptions {
                name: "notes".into(),
                template: "minimal".into(),
                framework_path: Some(PathBuf::from("../open-ui")),
                path: None,
            }))
        );
        assert!(matches!(
            parse_str(&["new", "notes"]),
            Ok(Command::New(NewOptions { template, .. })) if template == "default"
        ));
        assert!(parse_str(&["new"])
            .unwrap_err()
            .contains("needs an app name"));
        assert!(parse_str(&["new", "a", "b"])
            .unwrap_err()
            .contains("unexpected"));
        assert!(parse_str(&["new", "a", "--template"])
            .unwrap_err()
            .contains("needs a value"));
    }

    #[test]
    fn dev_passes_arguments_after_double_dash_to_the_app() {
        assert_eq!(
            parse_str(&["dev", "--release", "--bin", "app", "--", "--release", "x"]),
            Ok(Command::Dev(DevOptions {
                release: true,
                bin: Some("app".into()),
                manifest_path: None,
                app_args: vec!["--release".into(), "x".into()],
            }))
        );
    }

    #[test]
    fn build_and_doctor_reject_unknown_arguments() {
        assert_eq!(
            parse_str(&[
                "build",
                "--debug",
                "--features",
                "macos,menu",
                "--locked",
                "--out",
                "out",
                "--folder",
                "app",
                "--allow-incomplete-notices"
            ]),
            Ok(Command::Build(BuildOptions {
                debug: true,
                features: Some("macos,menu".into()),
                locked: true,
                out: Some(PathBuf::from("out")),
                folder: Some("app".into()),
                allow_incomplete_notices: true,
                ..BuildOptions::default()
            }))
        );
        assert!(parse_str(&["build", "--target", "x"]).is_err());
        assert!(parse_str(&["doctor", "now"]).is_err());
        assert_eq!(
            parse_str(&["frobnicate"]).unwrap_err(),
            "unknown command `frobnicate`"
        );
    }

    /// The commands a newcomer tries first, from Cargo and other app tools.
    #[test]
    fn a_command_of_another_tool_is_answered_with_what_does_its_job() {
        for (typed, answer) in [
            ("run", "`div dev`"),
            ("serve", "`div dev`"),
            ("test", "`cargo test`"),
            ("init", "`div new <name>`"),
            ("add", "`cargo add <crate>`"),
            ("package", "`div build`"),
            ("clean", "`cargo clean`"),
            ("check", "`cargo check`"),
        ] {
            let error = parse_str(&[typed]).unwrap_err();
            assert!(error.starts_with(&format!("there is no command `{typed}`: ")));
            assert!(error.contains(answer), "{error}");
        }
    }
}
