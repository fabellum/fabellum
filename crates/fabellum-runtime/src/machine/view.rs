// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A display snapshot refers to resources of the compiled story. A static
//! track is a cue site; a computed loop stores its resolved path, because a
//! variable may drift after playback and the cue table cannot see variables.
//! No one-shot sound or other side effect comes from the slot.

use super::{Action, Durable, Site, Track};
use crate::{game::Game, render::Renderer};
use serde::{Deserialize, Serialize};

/// The resolved state of a looping channel. `Static` points back at its cue
/// site; `Dynamic` carries the resolved path a computed name produced (spec
/// §4.11).
#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "serde")]
enum TrackState {
    Static(Site),
    Dynamic(String),
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(crate = "serde", deny_unknown_fields)]
pub(super) struct View {
    scene: Option<Site>,
    screens: Vec<(Site, Vec<crate::render::Placement>)>,
    sprites: Vec<(Site, Option<Site>)>,
    dialogue: Option<(Site, Option<Site>)>,
    style: Option<Site>,
    language: Option<Site>,
    music: Option<TrackState>,
    ambient: Option<TrackState>,
    hidden: bool,
    main: bool,
}

fn cue<S: Durable>(site: Site) -> Option<Action> {
    S::cue(site).map(|(action, _, _)| action)
}

fn actor<S: Durable>(site: Site) -> Option<&'static str> {
    if let Some(Action::Show(name, tag, ..)) = cue::<S>(site) {
        Some(tag.unwrap_or(name))
    } else {
        None
    }
}

/// Resolve an observed loop action into its persisted state: a static track
/// keeps its cue site, a computed track keeps the resolved path.
fn track_state(track: Option<&Track>, site: Site) -> Option<TrackState> {
    track.map(|track| match track {
        Track::Static(_) => TrackState::Static(site),
        Track::Dynamic(path) => TrackState::Dynamic(path.clone()),
    })
}

fn screen<S: Durable>(site: Site) -> Option<(&'static str, &'static [crate::render::ScreenItem])> {
    match cue::<S>(site)? {
        Action::ShowScreen(name, items, _) => Some((name, items)),
        _ => None,
    }
}

impl View {
    fn ambient_track<S: Durable>(&self) -> Option<String> {
        match &self.ambient {
            Some(TrackState::Static(site)) => match cue::<S>(*site) {
                Some(Action::Ambient(Some(Track::Static(name)), _)) => Some(name.to_owned()),
                _ => None,
            },
            Some(TrackState::Dynamic(path)) => Some(path.clone()),
            None => None,
        }
    }

    pub fn keep_music(&mut self, current: &Self) {
        self.music.clone_from(&current.music);
    }

    pub fn dialogue(&self) -> Option<Site> {
        self.dialogue.map(|(site, _)| site)
    }

    pub fn observe<S: Durable>(&mut self, site: Site, action: &Action) {
        match action {
            Action::ShowScreen(name, _, positions) => {
                if let Some(entry) = self
                    .screens
                    .iter_mut()
                    .find(|(s, _)| screen::<S>(*s).is_some_and(|(n, _)| n == *name))
                {
                    *entry = (site, positions.clone());
                } else {
                    self.screens.push((site, positions.clone()));
                }
            }
            Action::HideScreen(name) => self
                .screens
                .retain(|(s, _)| screen::<S>(*s).is_some_and(|(n, _)| n != *name)),
            Action::Scene(..) => {
                self.scene = Some(site);
                self.sprites.clear();
                self.dialogue = None;
            }
            Action::Show(name, tag, _, _, _, z) => {
                let key = tag.unwrap_or(name);
                let depth = z.map(|_| site);
                if let Some(sprite) = self
                    .sprites
                    .iter_mut()
                    .find(|(s, _)| actor::<S>(*s) == Some(key))
                {
                    *sprite = (site, depth.or(sprite.1));
                } else {
                    self.sprites.push((site, depth));
                }
            }
            Action::Hide(name, _) => self.sprites.retain(|(s, _)| actor::<S>(*s) != Some(*name)),
            Action::Say(..) => self.dialogue = Some((site, self.language)),
            Action::Style(_) => self.style = Some(site),
            Action::Language(_) => self.language = Some(site),
            Action::Music(track, _) => self.music = track_state(track.as_ref(), site),
            Action::Ambient(track, _) => self.ambient = track_state(track.as_ref(), site),
            Action::MainMenu(on) => self.main = *on,
            Action::Window(show) => self.hidden = !*show,
            _ => {}
        }
    }

    pub fn valid<S: Durable>(&self) -> bool {
        let lang = |s| matches!(cue::<S>(s), Some(Action::Language(_)));
        let mut names = std::collections::HashSet::new();
        let mut screens = std::collections::HashSet::new();
        let valid_screens = self.screens.iter().all(|(site, positions)| {
            screen::<S>(*site)
                .is_some_and(|(name, items)| screens.insert(name) && items.len() == positions.len())
        });
        valid_screens && self.scene
            .is_none_or(|s| matches!(cue::<S>(s), Some(Action::Scene(..))))
            && self
                .style
                .is_none_or(|s| matches!(cue::<S>(s), Some(Action::Style(_))))
            && self.language.is_none_or(lang)
            && match &self.music {
                None | Some(TrackState::Dynamic(_)) => true,
                Some(TrackState::Static(s)) => {
                    matches!(cue::<S>(*s), Some(Action::Music(Some(_), _)))
                }
            }
            && match &self.ambient {
                None | Some(TrackState::Dynamic(_)) => true,
                Some(TrackState::Static(s)) => {
                    matches!(cue::<S>(*s), Some(Action::Ambient(Some(_), _)))
                }
            }
            && self.dialogue.is_none_or(|(s, l)| {
                matches!(cue::<S>(s), Some(Action::Say(..))) && l.is_none_or(lang)
            })
            && self.sprites.iter().all(|&(s, depth)| {
                let Some(Action::Show(name, tag, _, _, _, z)) = cue::<S>(s) else {
                    return false;
                };
                let key = tag.unwrap_or(name);
                names.insert(key)
                    && (z.is_none() || depth == Some(s))
                    && depth.is_none_or(|d| {
                        matches!(cue::<S>(d), Some(Action::Show(n, t, _, _, _, Some(_))) if t.unwrap_or(n) == key)
                    })
            })
    }

    pub async fn restore<S: Durable, R: Renderer>(&self, game: &mut Game<R>, previous: &Self) {
        let music = match &self.music {
            Some(TrackState::Static(site)) => match cue::<S>(*site) {
                Some(Action::Music(Some(Track::Static(name)), _)) => Some(name.to_owned()),
                _ => None,
            },
            Some(TrackState::Dynamic(path)) => Some(path.clone()),
            None => None,
        };
        game.restore_music(music).await;
        let ambient = self.ambient_track::<S>();
        if ambient != previous.ambient_track::<S>() {
            match ambient.as_deref() {
                Some(name) => {
                    game.play_ambient(name, crate::render::Fades::default())
                        .await;
                }
                None => game.stop_ambient(None).await,
            }
        }
        game.clear_stage();
        if let Some(Action::Scene(image, variant, _)) = self.scene.and_then(cue::<S>) {
            let mut scene = game.scene(image);
            if let Some(at) = variant {
                scene.at(at);
            }
            scene.play().await;
        }
        for &(site, depth) in &self.sprites {
            if let Some(Action::Show(name, tag, expr, at, _, _)) = cue::<S>(site) {
                let z = match depth.and_then(cue::<S>) {
                    Some(Action::Show(_, _, _, _, _, z)) => z,
                    _ => None,
                };
                game.show(name, tag, expr, at, None, z).await;
            }
        }
        for (site, positions) in &self.screens {
            if let Some((name, items)) = screen::<S>(*site) {
                game.adapter().show_screen(name, items, positions).await;
            }
        }
        if let Some(Action::Style(style)) = self.style.and_then(cue::<S>) {
            game.set_style(&style).await;
        }
        game.set_main_menu(self.main);
        if self.hidden {
            game.hide_window();
        } else {
            game.show_window();
        }
        let language = |site: Option<Site>| match site.and_then(cue::<S>) {
            Some(Action::Language(lang)) => Some(lang),
            _ => None,
        };
        if let Some((site, lang)) = self.dialogue
            && let Some(Action::Say(speaker, text)) = cue::<S>(site)
        {
            game.restore_dialogue(language(lang), speaker, text);
        }
        game.restore_language(language(self.language));
    }
}
