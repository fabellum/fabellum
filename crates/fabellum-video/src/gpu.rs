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

mod composite;
mod draw;
mod gallery;
mod renderer;
mod smoke;
mod smoke_state;
mod wait;

use smoke_state::Smoke;

const TRANSITION_FRAMES: f32 = 30.0;

/// A character currently on stage: real sprite art when `assets/characters/`
/// has it, a placeholder rectangle otherwise. `tag` is the instance key from
/// `as`, defaulting to the character name (spec §4.3).
struct Sprite {
    name: String,
    tag: String,
    label: String,
    transform: Option<Transform>,
    texture: Option<std::rc::Rc<Texture2D>>,
    /// A composite definition's canvas size (spec §4.3a): the sprite draws
    /// at this natural size instead of the default sprite box.
    canvas: Option<(u32, u32)>,
    zorder: i32,
}

enum ScreenDraw {
    Image(std::rc::Rc<Texture2D>, f32, f32),
    Text(&'static str, f32, f32),
}

/// Resolved sprite art: the texture to draw (`None` draws the placeholder
/// box) and the canvas size a composite definition draws at (spec §4.3a);
/// plain sprites pass `None` and use the default sprite box.
struct SpriteArt {
    texture: Option<std::rc::Rc<Texture2D>>,
    canvas: Option<(u32, u32)>,
}

/// The [`Renderer`](fabellum_runtime::render::Renderer) backend generated graphics games run on.
pub struct Gpu {
    bg: Color,
    scene_texture: Option<std::rc::Rc<Texture2D>>,
    textures: TextureBook,
    sounds: SoundBook,
    music: LoopChannel,
    ambient: LoopChannel,
    speaker: String,
    dialogue: crate::textbox::Dialogue,
    /// Whether the dialogue textbox is drawn: `window hide` clears it,
    /// `window show` restores it. The textbox starts visible (true).
    window_visible: bool,
    sprites: Vec<Sprite>,
    screens: Vec<(String, Vec<ScreenDraw>)>,
    paint_order: Vec<(usize, f32)>,
    menu: Vec<String>,
    /// The optional caption above the menu choices (spec §4.5); cleared with
    /// the menu whenever dialogue resumes.
    menu_caption: Option<String>,
    hover: Option<usize>,
    overlay: Option<Overlay>,
    slots: Option<fn() -> Vec<fabellum_runtime::save::SlotMeta>>,
    remaining: Option<std::time::Duration>,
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
    journal: std::rc::Rc<Vec<JournalEntry>>,
    transition: Option<TransitionState>,
    frames: u64,
    /// The scripted smoke-mode state read from the environment at startup.
    smoke: Smoke,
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
        let smoke = Smoke::new();
        let autoclose = smoke.autoclose();
        Self {
            bg: BLACK,
            scene_texture: None,
            textures: TextureBook::new(autoclose),
            sounds: SoundBook::new(autoclose),
            music: LoopChannel::default(),
            ambient: LoopChannel::default(),
            speaker: String::new(),
            dialogue: crate::textbox::Dialogue::default(),
            window_visible: true,
            sprites: Vec::new(),
            screens: Vec::new(),
            paint_order: Vec::new(),
            menu: Vec::new(),
            menu_caption: None,
            hover: None,
            overlay: None,
            slots: None,
            remaining: None,
            save_request: None,
            load_request: None,
            rollback_request: None,
            view_request: None,
            main_menu: false,
            quit_request: false,
            journal: std::rc::Rc::default(),
            transition: None,
            frames: 0,
            smoke,
            style: Style::default(),
            font: load_ttf_font_from_bytes(FONT_BYTES).expect("the bundled font loads"),
        }
    }

    /// Makes the first loadable of `paths` the backdrop, falling back to
    /// `color`, and plays `transition` from the previous backdrop.
    async fn set_scene(&mut self, color: Color, paths: &[String], transition: Option<&str>) {
        let texture = self.textures.load(paths).await;
        self.commit_scene(color, texture, transition).await;
    }

    /// Swaps the backdrop to the already-loaded `texture` and clears the
    /// stage the way a scene change does (spec §4.3a).
    async fn commit_scene(
        &mut self,
        color: Color,
        texture: Option<std::rc::Rc<Texture2D>>,
        transition: Option<&str>,
    ) {
        self.bg = color;
        self.clear_sprites();
        self.menu.clear();
        self.hover = None;
        // A new scene resets the dialogue frame: the picture is shown without
        // the previous text or speaker (spec §4.3a).
        self.dialogue.clear();
        self.speaker.clear();
        let kind = resolve_transition(transition, self.smoke.autoclose());
        if kind == Transition::None {
            self.scene_texture = texture;
            self.pump(2).await;
        } else {
            let from = self.scene_texture.take();
            self.scene_texture.clone_from(&texture);
            self.transition = Some(TransitionState::new(from, texture, kind, TRANSITION_FRAMES));
            play_transition(&mut self.transition).await;
            self.frames = 0;
        }
    }

    async fn slot_list(&mut self) -> Vec<fabellum_runtime::save::SlotMeta> {
        fabellum_runtime::storage::slots(self, self.slots).await
    }

    fn clear_sprites(&mut self) {
        self.sprites.clear();
        self.paint_order.clear();
    }

    /// Puts `character` on stage with `art` (spec §4.3a).
    async fn place_sprite(
        &mut self,
        character: &str,
        tag: Option<&str>,
        art: SpriteArt,
        expression: Option<&str>,
        transform: Option<&Transform>,
        zorder: Option<i32>,
    ) {
        upsert_sprite(
            &mut self.sprites,
            Sprite {
                name: character.to_string(),
                tag: tag.unwrap_or(character).to_string(),
                label: sprite_label(character, expression),
                transform: transform.cloned(),
                texture: art.texture,
                canvas: art.canvas,
                zorder: zorder.unwrap_or_default(),
            },
        );
        self.paint_order = paint_order(&self.sprites);
        self.pump(8).await;
    }
}

fn sprite_label(name: &str, expression: Option<&str>) -> String {
    expression.map_or_else(|| name.to_owned(), |e| format!("{name} ({e})"))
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

/// Adds `sprite` to the stage, replacing any sprite of the same tag in place:
/// showing an instance twice updates it instead of stacking a second copy, the
/// way Ren'Py keeps one sprite per instance tag (spec §4.3).
fn upsert_sprite(sprites: &mut Vec<Sprite>, sprite: Sprite) {
    match sprites
        .iter_mut()
        .find(|existing| existing.tag == sprite.tag)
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
    use super::{Sprite, sprite_label, upsert_sprite};
    use fabellum_runtime::render::Transform;

    fn sprite(name: &str, expression: Option<&str>, zoom: Option<f32>) -> Sprite {
        Sprite {
            name: name.to_string(),
            tag: name.to_string(),
            label: sprite_label(name, expression),
            transform: zoom.map(|zoom| Transform {
                zoom: Some(zoom),
                ..Transform::default()
            }),
            texture: None,
            canvas: None,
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
        assert_eq!(
            sprites[0].label,
            sprite_label(&sprites[0].name, Some("happy"))
        );
    }

    #[test]
    fn showing_a_different_character_keeps_both_sprites() {
        let mut sprites = Vec::new();
        upsert_sprite(&mut sprites, sprite("mei", None, None));
        upsert_sprite(&mut sprites, sprite("ken", None, None));
        assert_eq!(sprites.len(), 2);
    }

    #[test]
    fn different_tags_of_one_character_coexist() {
        let mut sprites = Vec::new();
        let mut first = sprite("ruby", None, None);
        first.tag = "a".to_string();
        let mut second = sprite("ruby", None, None);
        second.tag = "b".to_string();
        upsert_sprite(&mut sprites, first);
        upsert_sprite(&mut sprites, second);
        assert_eq!(sprites.len(), 2);
    }

    #[test]
    fn the_same_tag_replaces_the_instance() {
        let mut sprites = Vec::new();
        let mut first = sprite("ruby", Some("happy"), None);
        first.tag = "a".to_string();
        let mut again = sprite("ruby", Some("sad"), None);
        again.tag = "a".to_string();
        upsert_sprite(&mut sprites, first);
        upsert_sprite(&mut sprites, again);
        assert_eq!(sprites.len(), 1);
        assert_eq!(sprites[0].tag, "a");
        assert_eq!(sprites[0].label, sprite_label("ruby", Some("sad")));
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
