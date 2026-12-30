// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::history::{BUDGET, History};
use super::{Action, Durable, Event, Session, StoryError, disk, view::View};
use crate::{game::Game, render::Renderer};

/// Drives a story without storing its position on the async stack.
///
/// # Errors
/// Returns any rejected event or failed generated transition.
pub async fn play<R: Renderer, S: Durable>(mut game: Game<R>, story: S) -> Result<(), StoryError> {
    game.adapter().set_slot_source(disk::slots::<S>);
    let mut session = Session::new(story);
    let mut history = game
        .adapter()
        .supports_rollback()
        .then(|| History::new(BUDGET));
    let mut view = View::default();
    let mut action = session.step(session.ticket(), Event::Start)?;
    loop {
        view.observe::<S>(session.state.story.site(), &action);
        if let Some(log) = &mut history
            && journaled(&action, game.in_main_menu())
        {
            log.discard_before(game.journal().first());
            log.truncate(game.journal().end());
            if let Err(e) = remember(log, &session, &view) {
                eprintln!("fabellum: cannot retain rollback history: {e}");
                history = None;
            }
        }
        let mut load = None;
        let explicit = matches!(action, Action::Load(_));
        let event = match action {
            Action::Finished => return Ok(()),
            Action::HasSave(slot) => Event::Answer(load_slot::<S>(&mut game, slot).await.is_some()),
            Action::Save(slot) => {
                save_slot(&mut game, slot.to_owned(), &session.state, &view)
                    .await
                    .map_err(|e| StoryError::SaveFailed(e.kind()))?;
                Event::Completed
            }
            Action::Load(slot) => {
                load = Some(slot.to_owned());
                Event::Completed
            }
            other => perform(&mut game, other).await?,
        };
        if let (Some(Action::Pause(Some(left))), Some(remaining)) =
            (&mut session.state.pending, game.adapter().remaining_pause())
        {
            *left = remaining.min(*left);
        }
        if let Some(slot) = game.take_save_request() {
            if let Err(e) = save_slot(&mut game, slot.clone(), &session.state, &view).await {
                eprintln!("fabellum: cannot save {slot}: {e}");
            }
            action = if matches!(session.pending(), Some(Action::Overlay)) {
                session.step(session.ticket(), Event::Completed)?
            } else {
                repeat(&mut game, &session)?
            };
            continue;
        }
        if let Some(slot) = load.or_else(|| game.take_load_request()) {
            if let Some((saved, display)) = load_slot::<S>(&mut game, slot.clone()).await {
                if let Some(log) = &mut history {
                    *log = History::new(BUDGET);
                }
                game.truncate_history(0);
                display.restore::<S, R>(&mut game, &view).await;
                view = display;
                session.restore(&saved);
                eprintln!("fabellum: loaded {slot}");
                action = match session.pending() {
                    Some(Action::Save(_) | Action::Overlay) => {
                        session.step(session.ticket(), Event::Completed)?
                    }
                    Some(wait) => wait,
                    None => return Err(StoryError::InvalidPosition),
                };
                continue;
            }
            eprintln!("fabellum: cannot load {slot}: missing, invalid or incompatible checkpoint");
            if !explicit {
                action = repeat(&mut game, &session)?;
                continue;
            }
        }
        if let Some(index) = game.take_rollback_request() {
            if let Some(log) = &mut history
                && let Some((saved, mut display)) = recall::<S>(log, index)
            {
                log.truncate(index);
                game.truncate_history(index);
                display.keep_music(&view);
                display.restore::<S, R>(&mut game, &view).await;
                session.restore(&saved);
                view = display;
                action = session.pending().ok_or(StoryError::InvalidPosition)?;
                eprintln!("fabellum: rolled back to {index}");
            } else {
                eprintln!("fabellum: cannot restore rollback entry {index}");
                action = repeat(&mut game, &session)?;
            }
            continue;
        }
        action = session.step(session.ticket(), event)?;
    }
}

async fn load_slot<S: Durable>(
    game: &mut Game<impl Renderer>,
    slot: String,
) -> Option<(super::Snapshot<S>, View)> {
    crate::storage::run(game.adapter(), move || disk::load::<S>(&slot))
        .await
        .unwrap_or_else(|e| {
            eprintln!("fabellum: cannot read slot: {e}");
            None
        })
}

async fn save_slot<S: Durable>(
    game: &mut Game<impl Renderer>,
    slot: String,
    state: &super::Snapshot<S>,
    view: &View,
) -> std::io::Result<()> {
    let png = game.screenshot();
    let state = state.clone();
    let view = view.clone();
    crate::storage::run(game.adapter(), move || {
        disk::write(&slot, &state, &view, png.as_deref())
    })
    .await?
}

fn journaled(action: &Action, main_menu: bool) -> bool {
    matches!(action, Action::Say(..) | Action::Pause(_))
        || !main_menu && matches!(action, Action::Menu(..))
}

fn remember<S: Durable>(
    history: &mut History,
    session: &Session<S>,
    view: &View,
) -> std::io::Result<()> {
    let remaining = match session.state.pending {
        Some(Action::Pause(left)) => left,
        _ => None,
    };
    let bytes = serde_json::to_vec(&(&session.state.story, view, remaining))
        .map_err(std::io::Error::other)?;
    history.push(bytes)
}

fn recall<S: Durable>(history: &mut History, index: usize) -> Option<(super::Snapshot<S>, View)> {
    let bytes = history.get(index).ok()?;
    let (story, view, remaining): (S, View, Option<std::time::Duration>) =
        serde_json::from_slice(&bytes).ok()?;
    let (mut action, pc, offset) = story.state_cue(story.site())?;
    if let Some(left) = remaining {
        let Action::Pause(Some(total)) = &mut action else {
            return None;
        };
        if left > *total {
            return None;
        }
        *total = left;
    }
    if !story.valid(pc, offset) || !view.valid::<S>() || !journaled(&action, false) {
        return None;
    }
    Some((
        super::Snapshot {
            story,
            pending: Some(action),
        },
        view,
    ))
}

fn repeat<R: Renderer, S: Durable>(
    game: &mut Game<R>,
    session: &Session<S>,
) -> Result<Action, StoryError> {
    let action = session.pending().ok_or(StoryError::InvalidPosition)?;
    if journaled(&action, game.in_main_menu()) {
        game.retry_input();
    }
    Ok(action)
}

async fn perform<R: Renderer>(game: &mut Game<R>, action: Action) -> Result<Event, StoryError> {
    match action {
        Action::Overlay => game.overlay().await,
        Action::MainMenu(on) => game.set_main_menu(on),
        Action::Gallery => game.gallery().await,
        Action::Unlock(name) => game
            .achievements
            .unlock(&name)
            .map_err(|e| StoryError::AchievementWrite(name, e.kind()))?,
        Action::IsUnlocked(name) => {
            return Ok(Event::Answer(game.achievements.is_unlocked(&name)));
        }
        Action::HasSave(_) | Action::Load(_) | Action::Save(_) | Action::Finished => {
            return Err(StoryError::UnexpectedEvent);
        }
        Action::Yield => {
            tokio::task::yield_now().await;
            return Ok(Event::ResumeWork);
        }
        Action::Music(track, fade) => match track {
            Some(name) => game.play_music(name.as_str(), fade).await,
            None => game.stop_music(fade.fadeout).await,
        },
        Action::Ambient(track, fade) => match track {
            Some(name) => game.play_ambient(name.as_str(), fade).await,
            None => game.stop_ambient(fade.fadeout).await,
        },
        Action::StopSound(fadeout) => game.stop_sound(fadeout).await,
        Action::Sound(path) => {
            game.play_sound(path.as_str()).await;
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
        Action::Show(character, tag, expression, at, with, z) => {
            game.show(character, tag, expression, at, with, z).await;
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
            return Ok(Event::Choice(game.menu(caption, &prompts).await));
        }
        Action::ShowScreen(_) | Action::HideScreen(_) => {
            // Screen rendering is graphics-only and deferred (spec §4.16);
            // v0.1 shown screens are non-interactive, so nothing to perform.
        }
    }
    Ok(Event::Completed)
}
