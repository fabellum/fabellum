// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Playback of consecutive dialogue lines with checkpoint handling.

use crate::game::Game;
use crate::render::Renderer;
use crate::save::{CheckpointStory, handle_overlay};

/// Plays a sequence of dialogue lines. An absent speaker denotes narration.
/// Returns whether a load or rollback should end the current label.
pub async fn play(
    game: &mut Game<impl Renderer>,
    label: &str,
    story: &mut impl CheckpointStory,
    lines: &[(Option<&str>, &str)],
) -> bool {
    for &(speaker, text) in lines {
        if let Some(speaker) = speaker {
            game.say(speaker, text).await;
        } else {
            game.narrator(text).await;
        }
        if handle_overlay(game, label, story).await {
            return true;
        }
    }
    false
}
