// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The GPU backend: draws scenes, sprite placeholders, dialogue, and menus
//! through macroquad, driving the story frame by frame.

use fabellum_runtime::render::{Renderer, Style, Transform};
use macroquad::audio::play_sound_once;
use macroquad::color::Color;
use macroquad::color::colors::BLACK;
use macroquad::input::{
    KeyCode, MouseButton, is_key_pressed, is_mouse_button_pressed, mouse_position,
};
use macroquad::text::{Font, load_ttf_font_from_bytes};
use macroquad::texture::Texture2D;
use macroquad::window::{next_frame, screen_height};

use crate::assets::{TextureBook, character_candidates, scene_candidates};
use crate::audio::{MusicChannel, SoundBook};
use crate::backdrop::scene_color;
use crate::font::FONT_BYTES;
use crate::menu::row_at;
use crate::transition::{Transition, TransitionState, play_transition, resolve_transition};

mod draw;

const TRANSITION_FRAMES: f32 = 30.0;
const SMOKE_FRAME_CAP: u64 = 600;
const NUMBER_CODES: [KeyCode; 9] = [
    KeyCode::Key1,
    KeyCode::Key2,
    KeyCode::Key3,
    KeyCode::Key4,
    KeyCode::Key5,
    KeyCode::Key6,
    KeyCode::Key7,
    KeyCode::Key8,
    KeyCode::Key9,
];

/// A character currently on stage: real sprite art when `assets/characters/`
/// has it, a placeholder rectangle otherwise.
struct Sprite {
    name: String,
    expression: Option<String>,
    transform: Option<Transform>,
    texture: Option<Texture2D>,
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
    transition: Option<TransitionState>,
    frames: u64,
    autoclose: bool,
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
            transition: None,
            frames: 0,
            autoclose,
            style: Style::default(),
            font: load_ttf_font_from_bytes(FONT_BYTES).expect("the bundled font loads"),
        }
    }

    /// Renders frames until the player clicks, presses Space, or Enter.
    async fn wait_advance(&mut self) {
        loop {
            self.draw();
            next_frame().await;
            self.frames += 1;
            if self.autoclose {
                if self.frames.is_multiple_of(20) {
                    self.frames = 0;
                    return;
                }
                if self.frames > SMOKE_FRAME_CAP {
                    std::process::exit(1);
                }
                continue;
            }
            if is_mouse_button_pressed(MouseButton::Left)
                || is_key_pressed(KeyCode::Space)
                || is_key_pressed(KeyCode::Enter)
            {
                self.frames = 0;
                return;
            }
        }
    }

    /// Renders the menu until the player picks a row (smoke mode: option 0).
    async fn wait_choice(&mut self) -> usize {
        loop {
            let (_, mouse_y) = mouse_position();
            self.hover = row_at(mouse_y, screen_height(), self.menu.len());
            self.draw();
            next_frame().await;
            self.frames += 1;
            if self.autoclose {
                if self.frames.is_multiple_of(30) {
                    self.frames = 0;
                    return 0;
                }
                if self.frames > SMOKE_FRAME_CAP {
                    std::process::exit(1);
                }
                continue;
            }
            if is_mouse_button_pressed(MouseButton::Left)
                && let Some(picked) = self.hover
            {
                self.frames = 0;
                return picked;
            }
            for (index, code) in NUMBER_CODES.iter().enumerate() {
                if is_key_pressed(*code) && index < self.menu.len() {
                    self.frames = 0;
                    return index;
                }
            }
        }
    }

    /// Renders `frames` frames.
    async fn pump(&mut self, frames: u64) {
        for _ in 0..frames {
            self.draw();
            next_frame().await;
        }
        self.frames = 0;
    }

    /// Makes the first loadable of `paths` the backdrop, falling back to
    /// `color`, and plays `transition` from the previous backdrop.
    async fn set_scene(&mut self, color: Color, paths: &[String], transition: Option<&str>) {
        self.bg = color;
        let next = self.textures.load(paths).await;
        self.sprites.clear();
        self.menu.clear();
        self.hover = None;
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

    async fn show(
        &mut self,
        character: &str,
        expression: Option<&str>,
        transform: Option<&Transform>,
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
    ) {
        self.place_sprite(character, &[path.to_string()], expression, transform)
            .await;
    }

    async fn hide(&mut self, character: &str) {
        self.sprites.retain(|sprite| sprite.name != character);
        self.pump(4).await;
    }

    async fn choose(&mut self, prompts: &[&str]) -> usize {
        self.menu = prompts.iter().map(|prompt| (*prompt).to_string()).collect();
        self.hover = None;
        self.wait_choice().await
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
