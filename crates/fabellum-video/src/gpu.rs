// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The GPU backend: draws scenes, sprite placeholders, dialogue, and menus
//! through macroquad, driving the story frame by frame.

use fabellum_runtime::journal::JournalEntry;
use fabellum_runtime::render::{GalleryItem, Renderer, Style, Transform};
use macroquad::audio::play_sound_once;
use macroquad::color::Color;
use macroquad::color::colors::BLACK;
use macroquad::text::{Font, load_ttf_font_from_bytes};
use macroquad::texture::Texture2D;

use crate::assets::{TextureBook, character_candidates, scene_candidates};
use crate::audio::{MusicChannel, SoundBook};
use crate::backdrop::scene_color;
use crate::font::FONT_BYTES;
use crate::overlay::Overlay;
use crate::transition::{Transition, TransitionState, play_transition, resolve_transition};
use std::future::Future;

mod draw;
mod gallery;
mod smoke;
mod wait;

const TRANSITION_FRAMES: f32 = 30.0;

/// A character currently on stage: real sprite art when `assets/characters/`
/// has it, a placeholder rectangle otherwise.
struct Sprite {
    name: String,
    expression: Option<String>,
    transform: Option<Transform>,
    texture: Option<Texture2D>,
}

/// How the run was started: a real player at a window, or a scripted
/// headless pass (`FBL_SMOKE_*` / `FBL_AUTOCLOSE` in the environment).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Session {
    /// A person is at the window: waits block on input, and a post-save
    /// re-wait parks on the line the player saved on.
    Live,
    /// A script drives the game: waits auto-advance, and a post-save
    /// re-wait returns at once because there is no player to wait for.
    Smoke,
}

/// The [`Renderer`] backend generated graphics games run on.
pub struct Gpu {
    bg: Color,
    scene_texture: Option<Texture2D>,
    textures: TextureBook,
    sounds: SoundBook,
    music: MusicChannel,
    speaker: String,
    text: String,
    sprites: Vec<Sprite>,
    menu: Vec<String>,
    hover: Option<usize>,
    overlay: Option<Overlay>,
    save_request: Option<String>,
    load_request: Option<String>,
    rollback_request: Option<usize>,
    /// The CG queued for full-screen viewing; the gallery wait picks it up.
    view_request: Option<String>,
    /// Main-menu mode (`main_menu on`): Esc asks before quitting instead of
    /// opening the in-game overlay.
    main_menu: bool,
    /// Set by the confirm-quit dialog's Yes row; every wait loop exits the
    /// run on it.
    quit_request: bool,
    journal: Vec<JournalEntry>,
    smoke_load: Option<String>,
    /// A save requested on the first drawn frame (`FBL_SMOKE_SAVE` or
    /// `FBL_SMOKE_SAVE_AT`).
    smoke_save_at: Option<String>,
    smoke_rollback: Option<usize>,
    smoke_quit: Option<String>,
    /// Gallery tile index `FBL_SMOKE_GALLERY` clicks automatically.
    smoke_gallery: Option<usize>,
    transition: Option<TransitionState>,
    frames: u64,
    /// `FBL_AUTOCLOSE` enables smoke mode (waits auto-advance, menus pick
    /// option 0, long waits exit 1).
    autoclose: bool,
    /// How the run was started; see [`Session`].
    session: Session,
    style: Style,
    font: Font,
}

impl Gpu {
    /// Creates a backend with an empty stage; `FBL_AUTOCLOSE` enables smoke
    /// mode (waits auto-advance, menus pick option 0, long waits exit 1).
    ///
    /// # Panics
    ///
    /// Panics outside a macroquad context: the bundled font loads through
    /// the GPU context, so this must run inside a `#[quad_main]` program.
    #[must_use]
    pub fn new() -> Self {
        let autoclose = std::env::var_os("FBL_AUTOCLOSE").is_some();
        let smoke = std::env::vars_os().any(|(key, _)| {
            key == "FBL_AUTOCLOSE" || key.to_string_lossy().starts_with("FBL_SMOKE")
        });
        let session = if smoke { Session::Smoke } else { Session::Live };
        Self {
            bg: BLACK,
            scene_texture: None,
            textures: TextureBook::new(autoclose),
            sounds: SoundBook::new(autoclose),
            music: MusicChannel::default(),
            speaker: String::new(),
            text: String::new(),
            sprites: Vec::new(),
            menu: Vec::new(),
            hover: None,
            overlay: None,
            save_request: None,
            load_request: None,
            rollback_request: None,
            view_request: None,
            main_menu: false,
            quit_request: false,
            journal: Vec::new(),
            smoke_load: std::env::var("FBL_SMOKE_LOAD")
                .ok()
                .filter(|slot| !slot.is_empty()),
            // `FBL_SMOKE_SAVE` and `FBL_SMOKE_SAVE_AT` both request a save
            // once the first frame has been drawn and its textures polled —
            // firing earlier would capture a scene whose backdrop has not
            // loaded yet (a black or half-drawn thumbnail).
            smoke_save_at: std::env::var("FBL_SMOKE_SAVE")
                .ok()
                .filter(|slot| !slot.is_empty())
                .or_else(|| {
                    std::env::var("FBL_SMOKE_SAVE_AT")
                        .ok()
                        .filter(|s| !s.is_empty())
                }),
            smoke_rollback: std::env::var("FBL_SMOKE_ROLLBACK")
                .ok()
                .and_then(|value| value.parse().ok()),
            smoke_quit: std::env::var("FBL_SMOKE_QUIT")
                .ok()
                .filter(|value| !value.is_empty()),
            smoke_gallery: std::env::var("FBL_SMOKE_GALLERY")
                .ok()
                .and_then(|value| value.parse().ok()),
            transition: None,
            frames: 0,
            autoclose,
            session,
            style: Style::default(),
            font: load_ttf_font_from_bytes(FONT_BYTES).expect("the bundled font loads"),
        }
    }

    /// Makes the first loadable of `paths` the backdrop, falling back to
    /// `color`, and plays `transition` from the previous backdrop.
    async fn set_scene(&mut self, color: Color, paths: &[String], transition: Option<&str>) {
        self.bg = color;
        let next = self.textures.load(paths).await;
        self.sprites.clear();
        self.menu.clear();
        self.hover = None;
        // A new scene resets the dialogue frame: the picture is shown without
        // the previous text or speaker (spec §4.3a).
        self.text.clear();
        self.speaker.clear();
        let kind = resolve_transition(transition, self.autoclose);
        if kind == Transition::None {
            self.scene_texture = next;
            self.pump(2).await;
        } else {
            let from = self.scene_texture.take();
            self.scene_texture.clone_from(&next);
            self.transition = Some(TransitionState::new(from, next, kind, TRANSITION_FRAMES));
            play_transition(&mut self.transition).await;
            self.frames = 0;
        }
    }

    /// Puts `character` on stage with the first loadable of `paths`.
    async fn place_sprite(
        &mut self,
        character: &str,
        paths: &[String],
        expression: Option<&str>,
        transform: Option<&Transform>,
    ) {
        let texture = self.textures.load(paths).await;
        upsert_sprite(
            &mut self.sprites,
            Sprite {
                name: character.to_string(),
                expression: expression.map(str::to_string),
                transform: transform.cloned(),
                texture,
            },
        );
        self.pump(8).await;
    }
}

/// Adds `sprite` to the stage, replacing any sprite of the same character in
/// place: showing a character twice updates them instead of stacking a second
/// copy, the way Ren'Py keeps one sprite per character name.
fn upsert_sprite(sprites: &mut Vec<Sprite>, sprite: Sprite) {
    match sprites
        .iter_mut()
        .find(|existing| existing.name == sprite.name)
    {
        Some(existing) => {
            existing.expression = sprite.expression;
            existing.transform = sprite.transform;
            existing.texture = sprite.texture;
        }
        None => sprites.push(sprite),
    }
}

impl Default for Gpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer for Gpu {
    async fn narrate(&mut self, text: &str) {
        self.menu.clear();
        self.hover = None;
        self.speaker.clear();
        self.text = text.to_string();
        self.wait_advance().await;
    }

    async fn say(&mut self, speaker: &str, text: &str) {
        self.menu.clear();
        self.hover = None;
        self.speaker = speaker.to_string();
        self.text = text.to_string();
        self.wait_advance().await;
    }

    async fn scene(&mut self, image: &str, variant: Option<&str>, transition: Option<&str>) {
        self.set_scene(
            scene_color(image),
            &scene_candidates(image, variant),
            transition,
        )
        .await;
    }

    /// Sprite transitions (character change/exit animations) are not animated
    /// yet: the transition is accepted and the sprite switches instantly.
    async fn show(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        _transition: Option<&str>,
    ) {
        self.place_sprite(
            character,
            &character_candidates(character, expression),
            expression,
            transform,
        )
        .await;
    }

    async fn scene_defined(&mut self, name: &str, path: &str, transition: Option<&str>) {
        self.set_scene(scene_color(name), &[path.to_string()], transition)
            .await;
    }

    async fn show_defined(
        &mut self,
        character: &str,
        path: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
        _transition: Option<&str>,
    ) {
        self.place_sprite(character, &[path.to_string()], expression, transform)
            .await;
    }

    async fn hide(&mut self, character: &str, _transition: Option<&str>) {
        self.sprites.retain(|sprite| sprite.name != character);
        self.pump(4).await;
    }

    async fn choose(&mut self, prompts: &[&str]) -> usize {
        self.menu = prompts.iter().map(|prompt| (*prompt).to_string()).collect();
        self.hover = None;
        self.wait_choice().await
    }

    async fn pause(&mut self) {
        // A pause changes no state: the current picture stays on screen until
        // the player advances (click, Space, or Enter).
        self.wait_advance().await;
    }

    async fn pause_for(&mut self, seconds: f64) {
        // Ren'Py parity: the pause ends when the duration elapses, but the
        // player can cut it short with a click, Space, or Enter; Esc still
        // opens the save/load overlay.
        self.wait_timed(seconds).await;
    }

    async fn overlay(&mut self) {
        // The `overlay` statement (spec §4.12): the save/load overlay opens
        // on its own and the story waits until the player is done with it.
        self.wait_overlay().await;
    }

    async fn gallery(&mut self, items: &[GalleryItem]) {
        // The `gallery` statement (spec §4.12b): the CG tiles open on their
        // own and the story waits until the player is done with them.
        self.wait_gallery(items).await;
    }

    fn set_main_menu(&mut self, on: bool) {
        // `main_menu on/off`: main-menu mode routes Esc to the quit
        // confirmation instead of the in-game save/load overlay.
        self.main_menu = on;
    }

    async fn play_music(&mut self, track: &str) {
        self.music.play(&mut self.sounds, track).await;
    }

    async fn stop_music(&mut self) {
        self.music.stop();
    }

    async fn play_sound(&mut self, path: &str) {
        if let Some(sound) = self.sounds.load(path).await {
            play_sound_once(&sound);
        }
    }

    async fn play_voice(&mut self, path: &str) {
        if let Some(sound) = self.sounds.load(path).await {
            play_sound_once(&sound);
        }
    }

    async fn set_style(&mut self, style: &Style) {
        self.style.clone_from(style);
    }

    fn preload_scene(
        &mut self,
        image: &str,
        variant: Option<&str>,
        path: Option<&str>,
    ) -> impl Future<Output = ()> {
        let candidates = match path {
            Some(path) => vec![path.to_string()],
            None => scene_candidates(image, variant),
        };
        self.textures.preload(&candidates);
        std::future::ready(())
    }

    fn preload_character(
        &mut self,
        character: &str,
        expression: Option<&str>,
        path: Option<&str>,
    ) -> impl Future<Output = ()> {
        let candidates = match path {
            Some(path) => vec![path.to_string()],
            None => character_candidates(character, expression),
        };
        self.textures.preload(&candidates);
        std::future::ready(())
    }

    fn take_save_request(&mut self) -> Option<String> {
        self.save_request.take()
    }

    fn take_load_request(&mut self) -> Option<String> {
        self.load_request.take()
    }

    fn take_rollback_request(&mut self) -> Option<usize> {
        self.rollback_request.take()
    }

    async fn rewait(&mut self) {
        // The overlay check re-waits here after writing a save, so the line
        // stays on screen instead of advancing. A scripted run has no player
        // to wait for: the pass continues at once.
        if self.session == Session::Smoke {
            return;
        }
        self.wait_advance().await;
    }

    fn sync_journal(&mut self, entries: &[JournalEntry]) {
        self.journal.clear();
        self.journal.extend_from_slice(entries);
    }

    fn screenshot(&self) -> Option<Vec<u8>> {
        // The framebuffer is only valid until the next swap, and this runs
        // after the presented frame was already swapped out. Redraw the
        // current scene state, then read it back in the same breath so the
        // capture sees real pixels instead of an undefined (black) buffer.
        self.draw();
        let image = macroquad::texture::get_screen_data();
        // glReadPixels hands the frame back bottom-up while every other
        // image in the engine is top-down: flip the rows before encoding,
        // or the thumbnail lands mirrored on the Y axis.
        let mut pixels = image.bytes;
        crate::capture::flip_rows(&mut pixels, usize::from(image.width));
        crate::capture::encode_png(&pixels, u32::from(image.width), u32::from(image.height))
    }
}

#[cfg(test)]
mod tests {
    use super::{Sprite, upsert_sprite};
    use fabellum_runtime::render::Transform;

    fn sprite(name: &str, expression: Option<&str>, zoom: Option<f32>) -> Sprite {
        Sprite {
            name: name.to_string(),
            expression: expression.map(str::to_string),
            transform: zoom.map(|zoom| Transform {
                zoom: Some(zoom),
                ..Transform::default()
            }),
            texture: None,
        }
    }

    #[test]
    fn showing_the_same_character_replaces_the_previous_sprite() {
        let mut sprites = Vec::new();
        upsert_sprite(&mut sprites, sprite("mei", Some("neutral"), None));
        upsert_sprite(&mut sprites, sprite("mei", Some("happy"), None));
        assert_eq!(sprites.len(), 1);
        assert_eq!(sprites[0].expression.as_deref(), Some("happy"));
    }

    #[test]
    fn showing_a_different_character_keeps_both_sprites() {
        let mut sprites = Vec::new();
        upsert_sprite(&mut sprites, sprite("mei", None, None));
        upsert_sprite(&mut sprites, sprite("ken", None, None));
        assert_eq!(sprites.len(), 2);
    }

    #[test]
    fn replacing_a_sprite_updates_its_transform_in_place() {
        let mut sprites = Vec::new();
        upsert_sprite(&mut sprites, sprite("mei", None, Some(1.0)));
        upsert_sprite(&mut sprites, sprite("mei", None, Some(0.5)));
        assert_eq!(sprites.len(), 1);
        let zoom = sprites[0]
            .transform
            .as_ref()
            .and_then(|transform| transform.zoom);
        assert_eq!(zoom, Some(0.5));
    }
}
