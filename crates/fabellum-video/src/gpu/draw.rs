// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Frame painting for the GPU backend: backdrop, sprites, menu, and the
//! dialogue text box. The async driving lives in [`super::Gpu`].

use std::str::FromStr;

use macroquad::color::Color;
use macroquad::color::colors::{WHITE, YELLOW};
use macroquad::input::mouse_position;
use macroquad::math::vec2;
use macroquad::shapes::draw_rectangle;
use macroquad::text::{TextParams, draw_text_ex};
use macroquad::texture::{DrawTextureParams, draw_texture_ex};
use macroquad::window::{clear_background, screen_height, screen_width};

use crate::backdrop::placeholder_color;
use crate::font::metrics;
use crate::layout::{
    LINE_HEIGHT, SPRITE_SLOT, TEXTBOX_HEIGHT, first_line_baseline, placement, speaker_baseline,
    textbox_top, textbox_visible,
};
use crate::menu::{ROW_HEIGHT, band_top, baseline_in_row, row_index_at};
use crate::textbox::wrap_text;

use super::Gpu;

const CHAR_WIDTH: f32 = 12.0;
/// The dialogue text size the layout is tuned for; `style size` scales it.
const TEXT_SIZE: f32 = 24.0;
/// The menu prompt size.
const MENU_TEXT_SIZE: f32 = 28.0;

/// macroquad's `TextParams` wants the font size as `u16`, while `style size`
/// is an `f32` and workspace pedantic forbids `as` casts — so convert through
/// the rounded decimal string. Sizes that cannot be represented (negative,
/// NaN, past `u16::MAX`) become 0; the old `as` cast wrapped them to garbage.
fn font_size(size: f32) -> u16 {
    u16::from_str(&format!("{size:.0}")).unwrap_or(0)
}

impl Gpu {
    /// Draws `text` with the bundled font; `y` is the text's baseline.
    fn draw_line(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        draw_text_ex(
            text,
            x,
            y,
            TextParams {
                font: Some(&self.font),
                font_size: font_size(size),
                color,
                ..Default::default()
            },
        );
    }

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
        if textbox_visible(&self.text) {
            self.draw_textbox();
        }
        self.draw_overlay();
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
                self.draw_line(&label, placed.x, placed.y - 10.0, 20.0, tint);
            }
            row_x += SPRITE_SLOT;
        }
    }

    pub(super) fn draw_menu(&self) {
        if self.menu.is_empty() {
            return;
        }
        // Walk rows in `f32` space (std has no float→integer conversion),
        // centering each prompt's ink band in its hit-test row so the hover
        // highlight matches what the player sees.
        let (ascent, descent) = metrics(MENU_TEXT_SIZE);
        let mut row_top = band_top(screen_height(), self.menu.len());
        for (index, prompt) in self.menu.iter().enumerate() {
            let color = if self.hover == Some(index) {
                YELLOW
            } else {
                WHITE
            };
            let baseline = baseline_in_row(row_top, ROW_HEIGHT, ascent, descent);
            self.draw_line(prompt, 40.0, baseline, MENU_TEXT_SIZE, color);
            row_top += ROW_HEIGHT;
        }
    }

    pub(super) fn draw_textbox(&self) {
        let height = screen_height();
        let top = textbox_top(height, self.style.yalign);
        let background = self.style.background.unwrap_or([0.0, 0.0, 0.0]);
        let shade = Color::new(
            background[0],
            background[1],
            background[2],
            self.style.alpha.unwrap_or(0.75),
        );
        draw_rectangle(0.0, top, screen_width(), TEXTBOX_HEIGHT, shade);
        // `style size` scales the whole textbox: glyph size, line spacing,
        // and the character slot width used for wrapping.
        let scale = self.style.size.unwrap_or(TEXT_SIZE) / TEXT_SIZE;
        let char_width = CHAR_WIDTH * scale;
        let line_height = LINE_HEIGHT * scale;
        let text_size = TEXT_SIZE * scale;
        // Baselines derive from the font's own metrics at the drawn size, so
        // the ink stays inside the textbox whatever ascent the font has.
        let (ascent, _descent) = metrics(text_size);
        let has_speaker = !self.speaker.is_empty();
        if has_speaker {
            let tint = self
                .style
                .speaker
                .map_or(YELLOW, |rgb| Color::new(rgb[0], rgb[1], rgb[2], 1.0));
            let baseline = speaker_baseline(top, ascent, scale);
            self.draw_line(&self.speaker, 40.0, baseline, text_size, tint);
        }
        // How many characters fit: walk the usable width in whole character
        // slots (std has no float→integer conversion to divide by instead).
        let usable = screen_width() - 80.0;
        let mut max_chars = 0usize;
        let mut used = 0.0;
        while used + char_width <= usable {
            used += char_width;
            max_chars += 1;
        }
        let lines = wrap_text(&self.text, max_chars);
        let mut base = first_line_baseline(top, has_speaker, ascent, scale);
        let tint = self
            .style
            .color
            .map_or(WHITE, |rgb| Color::new(rgb[0], rgb[1], rgb[2], 1.0));
        for line in &lines {
            self.draw_line(line, 40.0, base, text_size, tint);
            base += line_height;
        }
    }

    /// Draws the save/load overlay: a dim sheet over the whole screen with
    /// the current screen's rows, the hovered row and the keyboard selection
    /// lit in yellow.
    pub(super) fn draw_overlay(&self) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let height = screen_height();
        let shade = Color::new(0.0, 0.0, 0.0, 0.6);
        draw_rectangle(0.0, 0.0, screen_width(), height, shade);
        let rows = overlay.rows();
        let (_, mouse_y) = mouse_position();
        let hovered = row_index_at(mouse_y, height, rows.len());
        let (ascent, descent) = metrics(MENU_TEXT_SIZE);
        let mut row_top = band_top(height, rows.len());
        for (index, row) in rows.iter().enumerate() {
            let lit = hovered == Some(index) || overlay.selected() == Some(index);
            let color = if lit { YELLOW } else { WHITE };
            let baseline = baseline_in_row(row_top, ROW_HEIGHT, ascent, descent);
            self.draw_line(&row.text, 40.0, baseline, MENU_TEXT_SIZE, color);
            row_top += ROW_HEIGHT;
        }
    }
}
