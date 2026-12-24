// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The GPU backend: draws scenes, sprite placeholders, dialogue, and menus
//! through macroquad, driving the story frame by frame.

use fabellum_runtime::render::{Renderer, Transform};
use macroquad::audio::play_sound_once;
use macroquad::color::Color;
use macroquad::color::colors::{BLACK, WHITE, YELLOW};
use macroquad::input::{
    KeyCode, MouseButton, is_key_pressed, is_mouse_button_pressed, mouse_position,
};
use macroquad::math::vec2;
use macroquad::shapes::draw_rectangle;
use macroquad::text::draw_text;
use macroquad::texture::{DrawTextureParams, Texture2D, draw_texture_ex};
use macroquad::window::{clear_background, next_frame, screen_height, screen_width};

use crate::assets::{TextureBook, character_candidates, scene_candidates};
use crate::audio::{MusicChannel, SoundBook};
use crate::backdrop::{placeholder_color, scene_color};
use crate::layout::{SPRITE_SLOT, TEXTBOX_HEIGHT, placement};
use crate::menu::{ROW_HEIGHT, row_at, top_of};
use crate::textbox::wrap_text;
use crate::transition::{Transition, TransitionState, play_transition, resolve_transition};

const TRANSITION_FRAMES: f32 = 30.0;
const CHAR_WIDTH: f32 = 12.0;
const LINE_HEIGHT: f32 = 28.0;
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
}

impl Gpu {
    /// Creates a backend with an empty stage; `FBL_AUTOCLOSE` enables smoke
    /// mode (waits auto-advance, menus pick option 0, long waits exit 1).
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
        self.sprites.push(Sprite {
            name: character.to_string(),
            expression: expression.map(str::to_string),
            transform: transform.cloned(),
            texture,
        });
        self.pump(8).await;
    }

    fn draw(&self) {
        clear_background(self.bg);
        if let Some(state) = &self.transition {
            state.draw();
        } else if let Some(texture) = &self.scene_texture {
            let params = DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                ..Default::default()
            };
            draw_texture_ex(texture, 0.0, 0.0, WHITE, params);
        }
        self.draw_sprites();
        self.draw_menu();
        self.draw_textbox();
    }

    fn draw_sprites(&self) {
        let total: f32 = self.sprites.iter().map(|_| SPRITE_SLOT).sum();
        let mut row_x = (screen_width() - total) / 2.0;
        for sprite in &self.sprites {
            let placed = placement(
                row_x,
                screen_width(),
                screen_height(),
                sprite.transform.as_ref(),
            );
            if let Some(texture) = &sprite.texture {
                let params = DrawTextureParams {
                    dest_size: Some(vec2(placed.width, placed.height)),
                    rotation: placed.rotation,
                    ..Default::default()
                };
                let tint = Color::new(1.0, 1.0, 1.0, placed.alpha);
                draw_texture_ex(texture, placed.x, placed.y, tint, params);
            } else {
                let base = placeholder_color(&sprite.name);
                let color = Color::new(base.r, base.g, base.b, base.a * placed.alpha);
                draw_rectangle(placed.x, placed.y, placed.width, placed.height, color);
                let label = match &sprite.expression {
                    Some(expression) => format!("{} ({expression})", sprite.name),
                    None => sprite.name.clone(),
                };
                let tint = Color::new(1.0, 1.0, 1.0, placed.alpha);
                draw_text(&label, placed.x, placed.y - 10.0, 20.0, tint);
            }
            row_x += SPRITE_SLOT;
        }
    }

    fn draw_menu(&self) {
        if self.menu.is_empty() {
            return;
        }
        let mut y = top_of(screen_height()) + 15.0;
        for (index, prompt) in self.menu.iter().enumerate() {
            let color = if self.hover == Some(index) {
                YELLOW
            } else {
                WHITE
            };
            draw_text(prompt, 40.0, y, 28.0, color);
            y += ROW_HEIGHT;
        }
    }

    fn draw_textbox(&self) {
        let height = screen_height();
        let top = height - TEXTBOX_HEIGHT;
        let shade = Color::new(0.0, 0.0, 0.0, 0.75);
        draw_rectangle(0.0, top, screen_width(), TEXTBOX_HEIGHT, shade);
        if !self.speaker.is_empty() {
            draw_text(&self.speaker, 40.0, top + 10.0, 24.0, YELLOW);
        }
        // How many characters fit: walk the usable width in whole character
        // slots (std has no float→integer conversion to divide by instead).
        let usable = screen_width() - 80.0;
        let mut max_chars = 0usize;
        let mut used = 0.0;
        while used + CHAR_WIDTH <= usable {
            used += CHAR_WIDTH;
            max_chars += 1;
        }
        let lines = wrap_text(&self.text, max_chars);
        let mut base = if self.speaker.is_empty() {
            top + 20.0
        } else {
            top + 50.0
        };
        for line in &lines {
            draw_text(line, 40.0, base, 24.0, WHITE);
            base += LINE_HEIGHT;
        }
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
}
