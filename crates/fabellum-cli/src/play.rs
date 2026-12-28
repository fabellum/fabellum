// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `fabellum run`: build the story, then play it.

use crate::args::Backend;
use crate::build::{BuildError, build};
use crate::project;
use std::path::Path;
use std::process::Command;

/// Builds `game_dir` and runs the compiled story from within it, returning
/// the exit code; running from the game directory is what makes the
/// `assets/` convention resolve.
///
/// # Errors
///
/// Returns [`BuildError`] when the build fails or the game cannot be started.
pub fn play(game_dir: &Path, release: bool, backend: Backend) -> Result<i32, BuildError> {
    build(game_dir, release, backend)?;
    // Absolute on purpose: the game runs from its own directory (so `assets/`
    // resolves), which would break a relative binary path.
    let binary =
        std::path::absolute(project::binary(game_dir, release)?).map_err(|err| BuildError {
            message: format!("cannot resolve the game binary: {err}"),
        })?;
    let status = Command::new(&binary)
        .current_dir(game_dir)
        .status()
        .map_err(|err| BuildError {
            message: format!("cannot start the game: {err}"),
        })?;
    Ok(status.code().unwrap_or(1))
}
