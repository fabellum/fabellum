// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Playback of a pace script — narration, dialogue, and pauses — with
//! checkpoint handling.

use crate::game::Game;
use crate::render::Renderer;
use crate::save::{CheckpointStory, handle_overlay};

/// One step of a pace script: a narration line, a dialogue line, or a pause.
///
/// Text is a `'static` literal so generated scripts can live in top-level
/// `static` arrays outside the label's async function, keeping rustc's
/// memory use linear in story length.
#[derive(Clone, Copy)]
pub enum Step {
    /// Narration without a speaker.
    Narrator(&'static str),
    /// Dialogue with a speaker.
    Say(&'static str, &'static str),
    /// A pause; `Some(seconds)` is a timed pause, `None` waits for a click.
    Pause(Option<f64>),
}

/// Runs a pace script step by step, checking for overlay requests after
/// every step — the same guard the inline emission applies per statement.
/// Returns whether a load or rollback should end the current label.
pub async fn run(
    game: &mut Game<impl Renderer>,
    label: &str,
    story: &mut impl CheckpointStory,
    steps: &[Step],
) -> bool {
    for &step in steps {
        match step {
            Step::Narrator(text) => game.narrator(text).await,
            Step::Say(speaker, text) => game.say(speaker, text).await,
            Step::Pause(Some(seconds)) => game.pause_for(seconds).await,
            Step::Pause(None) => game.pause().await,
        }
        if handle_overlay(game, label, story).await {
            return true;
        }
    }
    false
}
