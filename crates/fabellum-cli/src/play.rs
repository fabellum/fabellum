// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `fabellum run`: build the story, then play it.

use crate::build::{BuildError, build};
use crate::project;
use std::path::Path;
use std::process::Command;

/// Builds `game_dir` and runs the compiled story, returning its exit code.
///
/// # Errors
///
/// Returns [`BuildError`] when the build fails or the game cannot be started.
pub fn play(game_dir: &Path, release: bool, graphics: bool) -> Result<i32, BuildError> {
    build(game_dir, release, graphics)?;
    let binary = project::binary(game_dir, release)?;
    let status = Command::new(&binary).status().map_err(|err| BuildError {
        message: format!("cannot start the game: {err}"),
    })?;
    Ok(status.code().unwrap_or(1))
}
