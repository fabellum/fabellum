// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The GPU backend: draws scenes, sprite placeholders, dialogue, and menus
//! through macroquad, driving the story frame by frame.

use fabellum_runtime::journal::JournalEntry;
use fabellum_runtime::render::{Style, Transform};
use macroquad::color::Color;
use macroquad::color::colors::BLACK;
use macroquad::text::{Font, load_ttf_font_from_bytes};
use macroquad::texture::Texture2D;

use crate::assets::TextureBook;
use crate::audio::{LoopChannel, SoundBook};
use crate::font::FONT_BYTES;
use crate::overlay::Overlay;
use crate::transition::{Transition, TransitionState, play_transition, resolve_transition};

mod draw;
mod fade;
mod gallery;
mod renderer;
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
    zorder: i32,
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

/// The [`Renderer`](fabellum_runtime::render::Renderer) backend generated graphics games run on.
pub struct Gpu {
    bg: Color,
    scene_texture: Option<Texture2D>,
    textures: TextureBook,
    sounds: SoundBook,
    music: LoopChannel,
    ambient: LoopChannel,
    speaker: String,
    text: String,
    sprites: Vec<Sprite>,
    paint_order: Vec<(usize, f32)>,
    menu: Vec<String>,
    /// The optional caption above the menu choices (spec §4.5); cleared with
    /// the menu whenever dialogue resumes.
    menu_caption: Option<String>,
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
            music: LoopChannel::default(),
            ambient: LoopChannel::default(),
            speaker: String::new(),
            text: String::new(),
            sprites: Vec::new(),
            paint_order: Vec::new(),
            menu: Vec::new(),
            menu_caption: None,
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
        self.clear_sprites();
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

    fn clear_sprites(&mut self) {
        self.sprites.clear();
        self.paint_order.clear();
    }

    /// Puts `character` on stage with the first loadable of `paths`.
    async fn place_sprite(
        &mut self,
        character: &str,
        paths: &[String],
        expression: Option<&str>,
        transform: Option<&Transform>,
        zorder: Option<i32>,
    ) {
        let texture = self.textures.load(paths).await;
        upsert_sprite(
            &mut self.sprites,
            Sprite {
                name: character.to_string(),
                expression: expression.map(str::to_string),
                transform: transform.cloned(),
                texture,
                zorder: zorder.unwrap_or_default(),
            },
        );
        self.paint_order = paint_order(&self.sprites);
        self.pump(8).await;
    }
}

/// Compute horizontal slots in show order and paint back to front. Stable
/// sorting keeps equal depths in their original order. Only stage edits
/// rebuild this list, so drawing a frame needs no allocation or sort.
fn paint_order(sprites: &[Sprite]) -> Vec<(usize, f32)> {
    let mut offset = 0.0;
    let mut slots = Vec::with_capacity(sprites.len());
    for index in 0..sprites.len() {
        slots.push((index, offset));
        offset += crate::layout::SPRITE_SLOT;
    }
    slots.sort_by_key(|&(index, _)| sprites[index].zorder);
    slots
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
            *existing = sprite;
        }
        None => sprites.push(sprite),
    }
}

impl Default for Gpu {
    fn default() -> Self {
        Self::new()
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
            zorder: 0,
        }
    }

    #[test]
    fn zorder_changes_paint_order_without_moving_layout_slots() {
        let mut sprites = Vec::new();
        for (name, depth) in [("mei", 5), ("ken", -2), ("rin", -2)] {
            let mut shown = sprite(name, None, None);
            shown.zorder = depth;
            upsert_sprite(&mut sprites, shown);
        }
        let order = |sprites: &[Sprite]| {
            super::paint_order(sprites)
                .into_iter()
                .map(|(index, _)| index)
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&sprites), [1, 2, 0]);
        let mut shown = sprite("mei", Some("happy"), None);
        shown.zorder = -3;
        upsert_sprite(&mut sprites, shown);
        assert_eq!(order(&sprites), [0, 1, 2]);
        assert_eq!(sprites[0].name, "mei");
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
