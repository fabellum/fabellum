// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Frame painting for the GPU backend: backdrop, sprites, menu, and the
//! dialogue text box. The async driving lives in [`super::Gpu`].

use macroquad::color::Color;
use macroquad::color::colors::{WHITE, YELLOW};
use macroquad::math::vec2;
use macroquad::shapes::draw_rectangle;
use macroquad::text::draw_text;
use macroquad::texture::{DrawTextureParams, draw_texture_ex};
use macroquad::window::{clear_background, screen_height, screen_width};

use crate::backdrop::placeholder_color;
use crate::layout::{SPRITE_SLOT, TEXTBOX_HEIGHT, placement};
use crate::menu::{ROW_HEIGHT, top_of};
use crate::textbox::wrap_text;

use super::Gpu;

const CHAR_WIDTH: f32 = 12.0;
const LINE_HEIGHT: f32 = 28.0;

impl Gpu {
    pub(super) fn draw(&self) {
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

    pub(super) fn draw_sprites(&self) {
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

    pub(super) fn draw_menu(&self) {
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

    pub(super) fn draw_textbox(&self) {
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
