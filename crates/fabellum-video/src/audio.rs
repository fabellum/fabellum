// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Audio loading: a cache of loaded sounds and the looping background channels.

use macroquad::audio::{PlaySoundParams, Sound, load_sound, play_sound, stop_sound};
use std::collections::HashMap;

/// Volume for the looping background channels (music, ambience); sound
/// effects play at full volume.
pub(crate) const BACKGROUND_VOLUME: f32 = 0.8;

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

/// A looping background channel (music or ambience): at most one track plays
/// at a time.
#[derive(Default)]
pub(crate) struct LoopChannel {
    current: Option<(String, Sound)>,
}

impl LoopChannel {
    /// Plays `track` looped, replacing whatever was playing; repeating the
    /// track that is already playing does nothing.
    pub(crate) async fn play(&mut self, book: &mut SoundBook, track: &str) {
        if self.is_playing(track) {
            return;
        }
        self.stop();
        if let Some(sound) = book.load(track).await {
            play_sound(
                &sound,
                PlaySoundParams {
                    looped: true,
                    volume: BACKGROUND_VOLUME,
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

    /// Whether `track` is the track currently playing; replaying it is a
    /// no-op, including when a fadeout asks for the same track again.
    #[must_use]
    pub(crate) fn is_playing(&self, track: &str) -> bool {
        self.current.as_ref().is_some_and(|(path, _)| path == track)
    }

    /// Detaches the current track from the channel without stopping it: the
    /// caller keeps it playing while a crossfade ramps its volume down.
    pub(crate) fn detach_current(&mut self) -> Option<Sound> {
        self.current.take().map(|(_, sound)| sound)
    }
}

/// Fraction of `duration` elapsed since a fade began, clamped to `[0, 1]`;
/// a non-positive duration counts as fully elapsed, so `fadeout 0` stops
/// the channel at once (Ren'Py parity).
#[must_use]
pub(crate) fn fade_fraction(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    (elapsed / duration).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::fade_fraction;

    #[test]
    fn fade_fraction_tracks_elapsed_over_duration() {
        assert!(fade_fraction(0.0, 2.0).abs() < 1e-6);
        assert!((fade_fraction(0.5, 2.0) - 0.25).abs() < 1e-6);
        assert!((fade_fraction(1.0, 2.0) - 0.5).abs() < 1e-6);
        assert!((fade_fraction(2.0, 2.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn fade_fraction_clamps_outside_the_duration() {
        assert!((fade_fraction(5.0, 2.0) - 1.0).abs() < 1e-6);
        assert!(fade_fraction(-1.0, 2.0).abs() < 1e-6);
    }

    #[test]
    fn a_zero_duration_fade_is_instantly_complete() {
        // Ren'Py parity: `fadeout 0` stops the channel at once.
        assert!((fade_fraction(0.0, 0.0) - 1.0).abs() < 1e-6);
        assert!((fade_fraction(1.0, 0.0) - 1.0).abs() < 1e-6);
    }
}
