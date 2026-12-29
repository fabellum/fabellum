// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Fabellum CLI library: `new`, `build`, `run` — stories, compiled.
//!
//! Both binaries (`fabellum` and its `fbl` alias) delegate to [`execute`],
//! which maps one parsed invocation onto the project/build/play modules.

pub mod args;
pub mod build;
pub mod import;
pub mod play;
pub mod project;
mod sdk;

use clap::error::ErrorKind;
use std::path::Path;

/// Runs one CLI invocation and returns the process exit code.
///
/// Exit codes: `0` success (including `--help`/`--version`), `1`
/// project/build failure, `2` usage error.
#[must_use]
pub fn execute(argv: &[String]) -> i32 {
    match args::parse(argv) {
        Err(err) => {
            // clap prints help/version to stdout and errors to stderr.
            let _ = err.print();
            if matches!(
                err.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) {
                0
            } else {
                2
            }
        }
        Ok(args::Command::New { name }) => match project::scaffold(Path::new(&name)) {
            Ok(()) => {
                println!(
                    "Created {name}/ — edit {name}/story.fbl, then run `fabellum run {name}`."
                );
                0
            }
            Err(err) => {
                eprintln!("error: {}", err.message);
                1
            }
        },
        Ok(args::Command::Build {
            path,
            release,
            backend,
        }) => {
            let dir = Path::new(path.as_deref().unwrap_or("."));
            match build::build(dir, release, backend) {
                Ok(()) => {
                    println!("Built {}.", dir.display());
                    0
                }
                Err(err) => {
                    eprintln!("error: {}", err.message);
                    1
                }
            }
        }
        Ok(args::Command::Run {
            path,
            release,
            backend,
        }) => {
            let dir = Path::new(path.as_deref().unwrap_or("."));
            match play::play(dir, release, backend) {
                Ok(code) => code,
                Err(err) => {
                    eprintln!("error: {}", err.message);
                    1
                }
            }
        }
        Ok(args::Command::Import { source, output }) => {
            let source = Path::new(&source);
            let output = output.as_deref().map(Path::new);
            match import::run(source, output) {
                Ok(imported) => {
                    for warning in &imported.warnings {
                        eprintln!("warning: {warning}");
                    }
                    println!(
                        "Imported {} → {}.",
                        source.display(),
                        imported.output.display()
                    );
                    0
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    1
                }
            }
        }
    }
}
