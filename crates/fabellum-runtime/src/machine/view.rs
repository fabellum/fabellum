// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A display snapshot only refers to resources of the compiled story.
//! No filesystem path, one-shot sound or side effect comes from the slot.

use super::{Action, Durable, Site};
use crate::{game::Game, render::Renderer};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(crate = "serde", deny_unknown_fields)]
pub(super) struct View {
    scene: Option<Site>,
    sprites: Vec<(Site, Option<Site>)>,
    dialogue: Option<(Site, Option<Site>)>,
    style: Option<Site>,
    language: Option<Site>,
    music: Option<Site>,
    ambient: Option<Site>,
    hidden: bool,
    main: bool,
}

fn cue<S: Durable>(site: Site) -> Option<Action> {
    S::cue(site).map(|(action, _, _)| action)
}

fn actor<S: Durable>(site: Site) -> Option<&'static str> {
    if let Some(Action::Show(name, ..)) = cue::<S>(site) {
        Some(name)
    } else {
        None
    }
}

impl View {
    fn ambient_track<S: Durable>(&self) -> Option<&'static str> {
        match self.ambient.and_then(cue::<S>) {
            Some(Action::Ambient(name, _)) => name,
            _ => None,
        }
    }

    pub fn keep_music(&mut self, current: &Self) {
        self.music = current.music;
    }

    pub fn dialogue(&self) -> Option<Site> {
        self.dialogue.map(|(site, _)| site)
    }

    pub fn observe<S: Durable>(&mut self, site: Site, action: &Action) {
        match action {
            Action::Scene(..) => {
                self.scene = Some(site);
                self.sprites.clear();
                self.dialogue = None;
            }
            Action::Show(name, _, _, _, z) => {
                let depth = z.map(|_| site);
                if let Some(sprite) = self
                    .sprites
                    .iter_mut()
                    .find(|(s, _)| actor::<S>(*s) == Some(*name))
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
            Action::Music(track, _) => self.music = track.map(|_| site),
            Action::Ambient(track, _) => self.ambient = track.map(|_| site),
            Action::MainMenu(on) => self.main = *on,
            Action::Window(show) => self.hidden = !*show,
            _ => {}
        }
    }

    pub fn valid<S: Durable>(&self) -> bool {
        let lang = |s| matches!(cue::<S>(s), Some(Action::Language(_)));
        let mut names = std::collections::HashSet::new();
        self.scene
            .is_none_or(|s| matches!(cue::<S>(s), Some(Action::Scene(..))))
            && self
                .style
                .is_none_or(|s| matches!(cue::<S>(s), Some(Action::Style(_))))
            && self.language.is_none_or(lang)
            && self
                .music
                .is_none_or(|s| matches!(cue::<S>(s), Some(Action::Music(Some(_), _))))
            && self
                .ambient
                .is_none_or(|s| matches!(cue::<S>(s), Some(Action::Ambient(Some(_), _))))
            && self.dialogue.is_none_or(|(s, l)| {
                matches!(cue::<S>(s), Some(Action::Say(..))) && l.is_none_or(lang)
            })
            && self.sprites.iter().all(|&(s, depth)| {
                let Some(Action::Show(name, _, _, _, z)) = cue::<S>(s) else {
                    return false;
                };
                names.insert(name)
                    && (z.is_none() || depth == Some(s))
                    && depth.is_none_or(
                        |d| matches!(cue::<S>(d),Some(Action::Show(n,_,_,_,Some(_))) if n==name),
                    )
            })
    }

    pub async fn restore<S: Durable, R: Renderer>(&self, game: &mut Game<R>, previous: &Self) {
        let music = match self.music.and_then(cue::<S>) {
            Some(Action::Music(Some(name), _)) => Some(name.to_owned()),
            _ => None,
        };
        game.restore_music(music).await;
        let ambient = self.ambient_track::<S>();
        if ambient != previous.ambient_track::<S>() {
            match ambient {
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
            if let Some(Action::Show(name, expr, at, _, _)) = cue::<S>(site) {
                let z = match depth.and_then(cue::<S>) {
                    Some(Action::Show(_, _, _, _, z)) => z,
                    _ => None,
                };
                game.show(name, expr, at, None, z).await;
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
