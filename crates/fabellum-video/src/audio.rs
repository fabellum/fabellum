// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Audio resources and playback handles live only in the graphics adapter.

#[cfg(not(target_arch = "wasm32"))]
use kira::sound::streaming::{StreamingSoundData, StreamingSoundHandle};
use kira::{
    AudioManager, AudioManagerSettings, DefaultBackend, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
};
use std::{collections::HashMap, io::Cursor, time::Duration};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(crate) enum OneShot {
    Effect,
    Voice,
}

fn decode(bytes: Vec<u8>) -> Option<StaticSoundData> {
    StaticSoundData::from_cursor(Cursor::new(bytes))
        .ok()
        .filter(|data| data.num_frames() > 0)
}

#[cfg(not(target_arch = "wasm32"))]
fn stream(path: &std::path::Path) -> Option<StreamingSoundData<kira::sound::FromFileError>> {
    let data = StreamingSoundData::from_file(path).ok()?;
    (data.duration() > Duration::from_secs(10)).then(|| data.loop_region(..))
}

fn fade(seconds: Option<f32>) -> Tween {
    Tween {
        duration: seconds
            .and_then(|value| Duration::try_from_secs_f32(value).ok())
            .unwrap_or_default(),
        ..Tween::default()
    }
}

fn loop_gain() -> f32 {
    // Kira expects decibels. Preserve the linear gain of 0.8.
    20.0 * 0.8_f32.log10()
}

fn fade_in(seconds: Option<f32>) -> Option<Tween> {
    let tween = fade(seconds);
    (!tween.duration.is_zero()).then_some(tween)
}

fn loop_clip(clip: &StaticSoundData, seconds: Option<f32>) -> StaticSoundData {
    clip.loop_region(..)
        .volume(loop_gain())
        .fade_in_tween(fade_in(seconds))
}

/// Keep decoded short clips shared. Create the device on first playback so
/// silent stories can run on systems without an audio output.
pub(crate) struct SoundBook {
    clips: HashMap<String, StaticSoundData>,
    effects: Vec<StaticSoundHandle>,
    manager: std::cell::OnceCell<Option<AudioManager<DefaultBackend>>>,
    verbose: bool,
}

impl SoundBook {
    pub(crate) fn new(verbose: bool) -> Self {
        Self {
            clips: HashMap::new(),
            effects: Vec::new(),
            manager: std::cell::OnceCell::new(),
            verbose,
        }
    }

    fn output(&mut self) -> Option<&mut AudioManager<DefaultBackend>> {
        self.manager.get_or_init(|| {
            AudioManager::new(AudioManagerSettings::default())
                .map_err(|err| eprintln!("fabellum: audio unavailable: {err}"))
                .ok()
        });
        self.manager.get_mut()?.as_mut()
    }

    fn loaded(&self, path: &str) {
        if self.verbose {
            eprintln!("fabellum: loaded {path}");
        }
    }

    async fn clip(&mut self, path: &str) -> Option<StaticSoundData> {
        if let Some(data) = self.clips.get(path) {
            return Some(data.clone());
        }
        let bytes = macroquad::file::load_file(path).await.ok();
        let Some(data) = bytes.and_then(decode) else {
            eprintln!("fabellum: could not load asset {path}");
            return None;
        };
        self.loaded(path);
        self.clips.insert(path.to_owned(), data.clone());
        Some(data)
    }

    pub(crate) async fn play_once(&mut self, path: &str, kind: OneShot) {
        if let Some(data) = self.clip(path).await
            && let Some(manager) = self.output()
        {
            match manager.play(data) {
                Ok(handle) => self.register(kind, handle),
                Err(err) => eprintln!("fabellum: could not play {path}: {err}"),
            }
        }
    }

    fn register(&mut self, kind: OneShot, handle: StaticSoundHandle) {
        if matches!(kind, OneShot::Effect) {
            self.effects
                .retain(|sound| sound.state() != kira::sound::PlaybackState::Stopped);
            self.effects.push(handle);
        }
    }

    pub(crate) fn stop_effects(&mut self, seconds: Option<f32>) {
        let tween = fade(seconds);
        for mut effect in self.effects.drain(..) {
            effect.stop(tween);
        }
    }

    async fn start_loop(&mut self, path: &str, fadein: Option<f32>) -> Option<Playing> {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.clips.contains_key(path)
            && let Some(data) = stream(path.as_ref())
        {
            let handle = self
                .output()?
                .play(data.volume(loop_gain()).fade_in_tween(fade_in(fadein)))
                .map_err(|err| eprintln!("fabellum: could not stream {path}: {err}"))
                .ok()?;
            if self.verbose {
                eprintln!("fabellum: streaming {path}");
            }
            return Some(Playing::Stream(handle));
        }
        let data = self.clip(path).await?;
        self.output()?
            .play(loop_clip(&data, fadein))
            .map(Playing::Clip)
            .map_err(|err| eprintln!("fabellum: could not play {path}: {err}"))
            .ok()
    }
}

enum Playing {
    Clip(StaticSoundHandle),
    #[cfg(not(target_arch = "wasm32"))]
    Stream(StreamingSoundHandle<kira::sound::FromFileError>),
}

#[derive(Default)]
pub(crate) struct LoopChannel {
    current: Option<(String, Playing)>,
}

impl LoopChannel {
    pub(crate) async fn play(
        &mut self,
        book: &mut SoundBook,
        path: &str,
        fades: fabellum_runtime::render::Fades,
    ) {
        if self.current.as_ref().is_some_and(|(name, _)| name == path) {
            return;
        }
        self.stop(fades.fadeout);
        if let Some(handle) = book.start_loop(path, fades.fadein).await {
            self.current = Some((path.to_owned(), handle));
        }
    }

    pub(crate) fn stop(&mut self, seconds: Option<f32>) {
        if let Some((_, mut handle)) = self.current.take() {
            match &mut handle {
                Playing::Clip(sound) => sound.stop(fade(seconds)),
                #[cfg(not(target_arch = "wasm32"))]
                Playing::Stream(sound) => sound.stop(fade(seconds)),
            }
        }
    }
}
