// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Command-line argument parsing: argv → [`Command`], backed by clap.
//!
//! Uses clap's builder API instead of `derive`: the workspace forbids clippy
//! lints on the command line, and derive macros expand to code carrying
//! `#[allow]` attributes, which clash with `forbid` and become a hard error in
//! a future Rust release (rust-lang/rust#81670).

use clap::error::ErrorKind;
use clap::{Arg, ArgAction, ArgMatches, Command as ClapCommand};

/// Mutually exclusive renderer and generator combinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Terminal,
    Graphics,
    Machine,
    MachineGraphics,
}

impl Backend {
    fn selected(args: &ArgMatches) -> Self {
        if args.get_flag("fsm") && args.get_flag("graphics") {
            Self::MachineGraphics
        } else if args.get_flag("fsm") {
            Self::Machine
        } else if args.get_flag("graphics") {
            Self::Graphics
        } else {
            Self::Terminal
        }
    }
}

/// One parsed CLI invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Create a new story project named `<name>`.
    New { name: String },
    /// Compile the story in `[path]` (default: current dir).
    Build {
        path: Option<String>,
        release: bool,
        backend: Backend,
    },
    /// Build and play the story in `[path]` (default: current dir).
    Run {
        path: Option<String>,
        release: bool,
        backend: Backend,
    },
    /// Convert a Ren'Py script `[src.rpy]` to Fabellum Script.
    Import {
        source: String,
        output: Option<String>,
    },
}

/// Builds the full `fabellum` command tree.
fn cli() -> ClapCommand {
    ClapCommand::new("fabellum")
        .about("Stories, compiled.")
        .version(concat!(
            "v",
            env!("CARGO_PKG_VERSION"),
            " — Stories, compiled."
        ))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(new_command())
        .subcommand(game_command(
            "build",
            "Compile the story in [path] (default: current dir)",
        ))
        .subcommand(game_command(
            "run",
            "Build and play the story in [path] (default: current dir)",
        ))
        .subcommand(import_command())
}

fn new_command() -> ClapCommand {
    ClapCommand::new("new")
        .about("Create a new story project named <name>")
        .arg(Arg::new("name").required(true).help("Project name"))
}

/// The `build` and `run` subcommands share one shape: a project path plus
/// build-mode flags.
fn game_command(name: &'static str, about: &'static str) -> ClapCommand {
    ClapCommand::new(name)
        .about(about)
        .arg(Arg::new("path").help("Project directory (default: current dir)"))
        .arg(
            Arg::new("release")
                .short('r')
                .long("release")
                .action(ArgAction::SetTrue)
                .help("Build an optimized binary"),
        )
        .arg(
            Arg::new("fsm")
                .long("fsm")
                .action(ArgAction::SetTrue)
                .help("Use the experimental native state machine"),
        )
        .arg(
            Arg::new("graphics")
                .short('g')
                .long("graphics")
                .action(ArgAction::SetTrue)
                .help("Build a graphics game in a macroquad window"),
        )
}

fn import_command() -> ClapCommand {
    ClapCommand::new("import")
        .about("Convert a Ren'Py script [src.rpy] to Fabellum Script")
        .arg(
            Arg::new("source")
                .required(true)
                .help("Ren'Py script to convert"),
        )
        .arg(Arg::new("output").help("Output Fabellum Script path"))
}

/// Parses `args` (the command line without the program name).
///
/// # Errors
///
/// Returns a [`clap::Error`] when the invocation is unknown, incomplete, or
/// carries invalid options. `--help`/`--version` surface as
/// [`ErrorKind::DisplayHelp`] / [`ErrorKind::DisplayVersion`] for the caller
/// to print.
pub fn parse(args: &[String]) -> Result<Command, clap::Error> {
    let matches = cli()
        .try_get_matches_from(std::iter::once("fabellum".to_owned()).chain(args.iter().cloned()))?;
    let Some((name, sub)) = matches.subcommand() else {
        // Unreachable: `subcommand_required` rejects empty invocations.
        return Err(clap::Error::raw(
            ErrorKind::MissingSubcommand,
            "missing subcommand",
        ));
    };
    Ok(match name {
        "new" => Command::New {
            name: required_text(sub, "name"),
        },
        "build" => Command::Build {
            path: sub.get_one::<String>("path").cloned(),
            release: sub.get_flag("release"),
            backend: Backend::selected(sub),
        },
        "run" => Command::Run {
            path: sub.get_one::<String>("path").cloned(),
            release: sub.get_flag("release"),
            backend: Backend::selected(sub),
        },
        "import" => Command::Import {
            source: required_text(sub, "source"),
            output: sub.get_one::<String>("output").cloned(),
        },
        other => {
            return Err(clap::Error::raw(
                ErrorKind::InvalidSubcommand,
                format!("unknown subcommand {other:?}"),
            ));
        }
    })
}

/// Returns a required argument's value; clap validation guarantees presence.
fn required_text(sub: &ArgMatches, id: &str) -> String {
    sub.get_one::<String>(id)
        .expect("required argument present after successful parse")
        .clone()
}

#[cfg(test)]
mod tests {
    use super::{Command, cli, parse};
    use clap::error::ErrorKind;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn expect_err(items: &[&str]) -> clap::Error {
        parse(&args(items)).expect_err("parsing should fail")
    }

    #[test]
    fn no_args_is_a_usage_error() {
        // clap surfaces the missing subcommand as a usage error (exit 2),
        // not as a successful help display.
        assert_eq!(
            expect_err(&[]).kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }

    #[test]
    fn new_takes_exactly_one_name() {
        assert_eq!(
            parse(&args(&["new", "demo"])).expect("valid"),
            Command::New {
                name: "demo".to_string()
            }
        );
        assert_eq!(
            expect_err(&["new"]).kind(),
            ErrorKind::MissingRequiredArgument
        );
        assert_eq!(
            expect_err(&["new", "a", "b"]).kind(),
            ErrorKind::UnknownArgument
        );
    }

    #[test]
    fn build_defaults_to_the_current_dir() {
        assert_eq!(
            parse(&args(&["build"])).expect("valid"),
            Command::Build {
                path: None,
                release: false,
                backend: super::Backend::Terminal
            }
        );
    }

    #[test]
    fn build_accepts_path_and_release_in_any_order() {
        assert_eq!(
            parse(&args(&["build", "game", "--release"])).expect("valid"),
            Command::Build {
                path: Some("game".to_string()),
                release: true,
                backend: super::Backend::Terminal
            }
        );
        assert_eq!(
            parse(&args(&["build", "--release", "game"])).expect("valid"),
            Command::Build {
                path: Some("game".to_string()),
                release: true,
                backend: super::Backend::Terminal
            }
        );
    }

    #[test]
    fn run_accepts_a_path() {
        assert_eq!(
            parse(&args(&["run", "game"])).expect("valid"),
            Command::Run {
                path: Some("game".to_string()),
                release: false,
                backend: super::Backend::Terminal
            }
        );
    }

    #[test]
    fn graphics_flag_selects_the_video_backend() {
        assert_eq!(
            parse(&args(&["build", "--graphics"])).expect("valid"),
            Command::Build {
                path: None,
                release: false,
                backend: super::Backend::Graphics
            }
        );
        assert_eq!(
            parse(&args(&["run", "game", "--graphics"])).expect("valid"),
            Command::Run {
                path: Some("game".to_string()),
                release: false,
                backend: super::Backend::Graphics
            }
        );
    }

    #[test]
    fn short_flags_stand_for_release_and_graphics() {
        assert_eq!(
            parse(&args(&["build", "-r"])).expect("valid"),
            Command::Build {
                path: None,
                release: true,
                backend: super::Backend::Terminal
            }
        );
        assert_eq!(
            parse(&args(&["run", "game", "-g"])).expect("valid"),
            Command::Run {
                path: Some("game".to_string()),
                release: false,
                backend: super::Backend::Graphics
            }
        );
        assert_eq!(
            parse(&args(&["build", "-rg"])).expect("valid"),
            Command::Build {
                path: None,
                release: true,
                backend: super::Backend::Graphics
            }
        );
    }

    #[test]
    fn version_and_help_are_handled_by_clap() {
        for flag in ["--version", "-V"] {
            assert_eq!(expect_err(&[flag]).kind(), ErrorKind::DisplayVersion);
        }
        for flag in ["help", "--help", "-h"] {
            assert_eq!(expect_err(&[flag]).kind(), ErrorKind::DisplayHelp);
        }
    }

    #[test]
    fn unknown_command_is_rejected() {
        let err = expect_err(&["frobnicate"]);
        assert!(err.to_string().contains("frobnicate"), "{err}");
    }

    #[test]
    fn unknown_option_is_rejected() {
        let err = expect_err(&["build", "--fast"]);
        assert!(err.to_string().contains("--fast"), "{err}");
    }

    #[test]
    fn duplicate_path_is_rejected() {
        assert!(parse(&args(&["build", "a", "b"])).is_err());
    }

    #[test]
    fn import_takes_a_source_and_optional_output() {
        assert_eq!(
            parse(&args(&["import", "game.rpy"])).expect("valid"),
            Command::Import {
                source: "game.rpy".to_string(),
                output: None,
            }
        );
        assert_eq!(
            parse(&args(&["import", "game.rpy", "out.fbl"])).expect("valid"),
            Command::Import {
                source: "game.rpy".to_string(),
                output: Some("out.fbl".to_string()),
            }
        );
        assert!(parse(&args(&["import"])).is_err());
        assert!(parse(&args(&["import", "a", "b", "c"])).is_err());
    }

    #[test]
    fn help_covers_every_command_and_flag() {
        let mut cli = cli();
        let help = cli.render_help().to_string();
        for word in ["new", "build", "run", "import", "--version"] {
            assert!(help.contains(word), "top-level help misses {word}: {help}");
        }
        let mut build = cli
            .find_subcommand("build")
            .expect("build subcommand")
            .clone();
        let build = build.render_help().to_string();
        for word in ["--release", "--graphics", "-r", "-g"] {
            assert!(build.contains(word), "build help misses {word}: {build}");
        }
    }
}
