// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Command-line argument parsing: argv → [`Command`].

use std::fmt;

/// One parsed CLI invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `fabellum new <name>` — create a story project.
    New { name: String },
    /// `fabellum build [path] [--release] [--graphics]` — transpile and compile a story.
    Build {
        path: Option<String>,
        release: bool,
        graphics: bool,
    },
    /// `fabellum run [path] [--release] [--graphics]` — build a story, then play it.
    Run {
        path: Option<String>,
        release: bool,
        graphics: bool,
    },
    /// `fabellum import <source.rpy> [dest.fbl]` — convert a Ren'Py script.
    Import {
        source: String,
        output: Option<String>,
    },
    /// `fabellum --version` / `fabellum -V`.
    Version,
    /// `fabellum help` / `--help` / `-h`.
    Help,
}

/// Why parsing failed; `message` is the user-facing explanation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgsError {
    /// Human-readable description of the problem.
    pub message: String,
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ArgsError {}

fn error(message: impl Into<String>) -> ArgsError {
    ArgsError {
        message: message.into(),
    }
}

/// The usage text printed for `help` and after every usage error.
pub const USAGE: &str = "\
fabellum — Stories, compiled.

Usage:
  fabellum new <name>    Create a new story project named <name>
  fabellum build [path]  Compile the story in [path] (default: current dir)
  fabellum run [path]    Build and play the story in [path] (default: current dir)
  fabellum import <src>  Convert a Ren'Py script [src.rpy] to Fabellum Script
  fabellum --version     Print the CLI version
  fabellum help          Print this message

Options:
  --release   Build an optimized binary (build and run only)
  --graphics  Build a graphics game in a macroquad window (build and run only)
";

/// Parses `args` (the command line without the program name).
///
/// # Errors
///
/// Returns [`ArgsError`] with a user-facing message when the invocation is
/// unknown, incomplete, or carries invalid options.
pub fn parse(args: &[String]) -> Result<Command, ArgsError> {
    match args {
        [] => Err(error("expected a command")),
        [flag] if matches!(flag.as_str(), "--version" | "-V") => Ok(Command::Version),
        [flag] if matches!(flag.as_str(), "help" | "--help" | "-h") => Ok(Command::Help),
        [command, rest @ ..] => match command.as_str() {
            "new" => parse_new(rest),
            "build" | "run" => parse_project(command, rest),
            "import" => parse_import(rest),
            other => Err(error(format!("unknown command '{other}'"))),
        },
    }
}

fn parse_new(rest: &[String]) -> Result<Command, ArgsError> {
    match rest {
        [name] => Ok(Command::New { name: name.clone() }),
        [] => Err(error("new requires a project name")),
        _ => Err(error("new takes exactly one project name")),
    }
}

fn parse_import(rest: &[String]) -> Result<Command, ArgsError> {
    let mut positional = Vec::new();
    for arg in rest {
        if arg.starts_with('-') && arg.len() > 1 {
            return Err(error(format!("unknown option '{arg}'")));
        }
        positional.push(arg.clone());
    }
    match positional.as_slice() {
        [source] => Ok(Command::Import {
            source: source.clone(),
            output: None,
        }),
        [source, output] => Ok(Command::Import {
            source: source.clone(),
            output: Some(output.clone()),
        }),
        [] => Err(error("import requires a Ren'Py script path")),
        _ => Err(error(
            "import takes a script path and an optional output path",
        )),
    }
}

fn parse_project(command: &str, rest: &[String]) -> Result<Command, ArgsError> {
    let (path, release, graphics) = parse_options(rest)?;
    if command == "build" {
        Ok(Command::Build {
            path,
            release,
            graphics,
        })
    } else {
        Ok(Command::Run {
            path,
            release,
            graphics,
        })
    }
}

fn parse_options(rest: &[String]) -> Result<(Option<String>, bool, bool), ArgsError> {
    let mut path: Option<String> = None;
    let mut release = false;
    let mut graphics = false;
    for arg in rest {
        match arg.as_str() {
            "--release" => release = true,
            "--graphics" => graphics = true,
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(error(format!("unknown option '{other}'")));
            }
            _ => {
                if path.is_some() {
                    return Err(error(format!("unexpected argument '{arg}'")));
                }
                path = Some(arg.clone());
            }
        }
    }
    Ok((path, release, graphics))
}

#[cfg(test)]
mod tests {
    use super::{Command, USAGE, parse};

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn no_args_is_a_usage_error() {
        let err = parse(&args(&[])).expect_err("no command");
        assert!(err.message.contains("command"), "{}", err.message);
    }

    #[test]
    fn new_takes_exactly_one_name() {
        assert_eq!(
            parse(&args(&["new", "demo"])).expect("valid"),
            Command::New {
                name: "demo".to_string()
            }
        );
        assert!(parse(&args(&["new"])).is_err());
        assert!(parse(&args(&["new", "a", "b"])).is_err());
    }

    #[test]
    fn build_defaults_to_the_current_dir() {
        assert_eq!(
            parse(&args(&["build"])).expect("valid"),
            Command::Build {
                path: None,
                release: false,
                graphics: false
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
                graphics: false
            }
        );
        assert_eq!(
            parse(&args(&["build", "--release", "game"])).expect("valid"),
            Command::Build {
                path: Some("game".to_string()),
                release: true,
                graphics: false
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
                graphics: false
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
                graphics: true
            }
        );
        assert_eq!(
            parse(&args(&["run", "game", "--graphics"])).expect("valid"),
            Command::Run {
                path: Some("game".to_string()),
                release: false,
                graphics: true
            }
        );
    }

    #[test]
    fn version_and_help_have_short_forms() {
        for flag in ["--version", "-V"] {
            assert_eq!(parse(&args(&[flag])).expect("valid"), Command::Version);
        }
        for flag in ["help", "--help", "-h"] {
            assert_eq!(parse(&args(&[flag])).expect("valid"), Command::Help);
        }
    }

    #[test]
    fn unknown_command_is_rejected() {
        let err = parse(&args(&["frobnicate"])).expect_err("unknown command");
        assert!(err.message.contains("unknown command"), "{}", err.message);
    }

    #[test]
    fn unknown_option_is_rejected() {
        let err = parse(&args(&["build", "--fast"])).expect_err("unknown option");
        assert!(err.message.contains("--fast"), "{}", err.message);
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
    fn usage_covers_every_command() {
        for word in [
            "new",
            "build",
            "run",
            "import",
            "--version",
            "help",
            "--graphics",
        ] {
            assert!(USAGE.contains(word), "USAGE misses {word}");
        }
    }
}
