// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Audio loading: a cache of loaded sounds and the looping music channel.

use macroquad::audio::{PlaySoundParams, Sound, load_sound, play_sound, stop_sound};
use std::collections::HashMap;

/// Background-music volume; sound effects play at full volume.
const MUSIC_VOLUME: f32 = 0.8;

/// Loads each sound once and remembers it; in smoke mode (`FBL_AUTOCLOSE`)
/// every loaded file is announced on stderr so tests can assert real audio
/// was picked up.
pub(crate) struct SoundBook {
    book: HashMap<String, Sound>,
    verbose: bool,
}

impl SoundBook {
    #[must_use]
    pub(crate) fn new(verbose: bool) -> Self {
        Self {
            book: HashMap::new(),
            verbose,
        }
    }

    /// Loads `path`, from cache when possible; `None` (with a warning) when
    /// the file is missing or unreadable.
    pub(crate) async fn load(&mut self, path: &str) -> Option<Sound> {
        if let Some(sound) = self.book.get(path) {
            return Some(sound.clone());
        }
        if let Ok(sound) = load_sound(path).await {
            if self.verbose {
                eprintln!("fabellum: loaded {path}");
            }
            self.book.insert(path.to_string(), sound.clone());
            Some(sound)
        } else {
            eprintln!("fabellum: could not load asset {path}");
            None
        }
    }
}

/// The looping background-music channel: at most one track plays at a time.
#[derive(Default)]
pub(crate) struct MusicChannel {
    current: Option<(String, Sound)>,
}

impl MusicChannel {
    /// Plays `track` looped, replacing whatever was playing; repeating the
    /// track that is already playing does nothing.
    pub(crate) async fn play(&mut self, book: &mut SoundBook, track: &str) {
        if self.current.as_ref().is_some_and(|(path, _)| path == track) {
            return;
        }
        self.stop();
        if let Some(sound) = book.load(track).await {
            play_sound(
                &sound,
                PlaySoundParams {
                    looped: true,
                    volume: MUSIC_VOLUME,
                },
            );
            self.current = Some((track.to_string(), sound));
        }
    }

    /// Stops the current track, if any.
    pub(crate) fn stop(&mut self) {
        if let Some((_, sound)) = self.current.take() {
            stop_sound(&sound);
        }
    }
}
