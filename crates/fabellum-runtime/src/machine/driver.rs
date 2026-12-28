// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Action, Event, Session, Story, StoryError};
use crate::{game::Game, render::Renderer};

/// Drives a story without storing its position on the async stack.
///
/// # Errors
/// Returns any rejected event or failed generated transition.
pub async fn play<R: Renderer>(mut game: Game<R>, story: impl Story) -> Result<(), StoryError> {
    let mut session = Session::new(story);
    let mut event = Event::Start;
    loop {
        let action = session.step(session.ticket(), event)?;
        if action == Action::Finished {
            return Ok(());
        }
        event = perform(&mut game, action).await?;
        // Never accept the fallback menu index or advance a line if the
        // renderer returned early to request a save, load or rollback.
        if game.take_save_request().is_some()
            || game.take_load_request().is_some()
            || game.take_rollback_request().is_some()
        {
            return Err(StoryError::UnsupportedSlotRequest);
        }
    }
}

async fn perform<R: Renderer>(game: &mut Game<R>, action: Action) -> Result<Event, StoryError> {
    match action {
        Action::Overlay => game.overlay().await,
        Action::MainMenu(on) => game.set_main_menu(on),
        Action::Gallery => game.gallery().await,
        Action::Unlock(name) => crate::achievements::try_unlock(name)
            .map_err(|e| StoryError::AchievementWrite(name, e.kind()))?,
        Action::IsUnlocked(name) => {
            return Ok(Event::Answer(crate::achievements::is_unlocked(name)));
        }
        Action::HasSave(slot) => return Ok(Event::Answer(crate::save::has(slot))),
        Action::Finished => return Err(StoryError::UnexpectedEvent),
        Action::Yield => {
            tokio::task::yield_now().await;
            return Ok(Event::ResumeWork);
        }
        Action::Music(track, fade) => match track {
            Some(name) => game.play_music(name, fade).await,
            None => game.stop_music(fade).await,
        },
        Action::Ambient(track, fade) => match track {
            Some(name) => game.play_ambient(name, fade).await,
            None => game.stop_ambient(fade).await,
        },
        Action::Sound(path) => {
            game.play_sound(path).await;
        }
        Action::Voice(path) => {
            game.play_voice(path).await;
        }
        Action::Hide(name, with) => {
            game.hide(name, with).await;
        }
        Action::Window(show) => {
            if show {
                game.show_window();
            } else {
                game.hide_window();
            }
        }
        Action::Style(style) => {
            game.set_style(&style).await;
        }
        Action::Language(lang) => {
            game.set_language(lang);
        }
        Action::PreloadScene(name, variant) => {
            game.preload_scene(name, variant).await;
        }
        Action::PreloadCharacter(name, expr) => {
            game.preload_character(name, expr).await;
        }
        Action::Pause(duration) => {
            if let Some(duration) = duration {
                game.pause_for(duration.as_secs_f64()).await;
            } else {
                game.pause().await;
            }
        }
        Action::Scene(image, at, transition) => {
            let mut scene = game.scene(image);
            if let Some(variant) = at {
                scene.at(variant);
            }
            if let Some(effect) = transition {
                scene.with(effect);
            }
            scene.play().await;
        }
        Action::Show(character, expression, at, with, z) => {
            game.show(character, expression, at, with, z).await;
        }
        Action::Say(speaker, text) => {
            if let Some(name) = speaker {
                game.say(name, text).await;
            } else {
                game.narrator(text).await;
            }
            return Ok(Event::Advance);
        }
        Action::Menu(caption, prompts) => {
            return Ok(Event::Choice(game.menu(caption, prompts).await));
        }
    }
    Ok(Event::Completed)
}
