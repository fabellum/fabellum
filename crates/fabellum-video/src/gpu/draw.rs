// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Frame painting for the GPU backend: backdrop, sprites, menu, and the
//! dialogue text box. The async driving lives in [`super::Gpu`].

use std::str::FromStr;

use macroquad::color::Color;
use macroquad::color::colors::{GRAY, WHITE, YELLOW};
use macroquad::input::mouse_position;
use macroquad::math::vec2;
use macroquad::shapes::draw_rectangle;
use macroquad::text::{TextParams, draw_text_ex, measure_text};
use macroquad::texture::{DrawTextureParams, Texture2D, draw_texture_ex};
use macroquad::window::{clear_background, screen_height, screen_width};

use crate::backdrop::placeholder_color;
use crate::font::metrics;
use crate::grid::Grid;
use crate::layout::{
    LINE_HEIGHT, SPRITE_SLOT, TEXTBOX_HEIGHT, first_line_baseline, placement, speaker_baseline,
    textbox_top, textbox_visible,
};
use crate::menu::{ROW_HEIGHT, band_top, baseline_in_row, caption_baseline, row_index_at};
use crate::overlay::{Overlay, Row, Screen, footer};
use crate::textbox::{char_capacity, wrap_text};

use super::Gpu;

const CHAR_WIDTH: f32 = 12.0;
/// The dialogue text size the layout is tuned for; `style size` scales it.
const TEXT_SIZE: f32 = 24.0;
/// The menu prompt size.
const MENU_TEXT_SIZE: f32 = 28.0;
/// The caption band at the bottom of a save cell: slot name above, date below.
const CELL_BAND: f32 = 40.0;
/// The slot name size inside a save cell.
const CELL_TEXT_SIZE: f32 = 18.0;
/// The save date size inside a save cell.
const CELL_DATE_SIZE: f32 = 13.0;
/// The dark fill inside a save cell's border.
const CELL_FILL: Color = Color::new(0.13, 0.13, 0.13, 1.0);
/// The date text color inside a save cell.
const CELL_DATE_TINT: Color = Color::new(0.72, 0.72, 0.72, 1.0);
/// The `3/7` page counter size below a paginated grid.
const PAGE_COUNTER_SIZE: f32 = 16.0;

/// macroquad's `TextParams` wants the font size as `u16`, while `style size`
/// is an `f32` and workspace pedantic forbids `as` casts — so convert through
/// the rounded decimal string. Sizes that cannot be represented (negative,
/// NaN, past `u16::MAX`) become 0; the old `as` cast wrapped them to garbage.
fn font_size(size: f32) -> u16 {
    u16::from_str(&format!("{size:.0}")).unwrap_or(0)
}

/// Draws `texture` fitted inside the `area_w`×`area_h` box at `x`, `y`,
/// centered and preserving the picture's aspect.
fn draw_thumbnail(texture: &Texture2D, x: f32, y: f32, area_w: f32, area_h: f32) {
    let tex_w = texture.width();
    let tex_h = texture.height();
    let (dw, dh) = if area_w / tex_w > area_h / tex_h {
        (area_h / tex_h * tex_w, area_h)
    } else {
        (area_w, area_w / tex_w * tex_h)
    };
    let params = DrawTextureParams {
        dest_size: Some(vec2(dw, dh)),
        ..Default::default()
    };
    draw_texture_ex(
        texture,
        x + (area_w - dw) / 2.0,
        y + (area_h - dh) / 2.0,
        WHITE,
        params,
    );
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
        if self.window_visible && textbox_visible(&self.text) {
            self.draw_textbox();
        }
        // A centered or opaque textbox must never paint over active choices.
        // The scene menu is decorative while the overlay is open: input goes
        // to the overlay, and drawing the menu underneath let its hover
        // highlight bleed through the dim sheet (bug #4).
        if self.overlay.is_none() {
            self.draw_menu();
        }
        self.draw_overlay();
    }

    pub(super) fn draw_sprites(&self) {
        let total: f32 = self.sprites.iter().map(|_| SPRITE_SLOT).sum();
        let row_x = (screen_width() - total) / 2.0;
        for &(index, offset) in &self.paint_order {
            let sprite = &self.sprites[index];
            let placed = placement(
                row_x + offset,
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
        // The caption (spec §4.5) sits above the band on the prompts' left
        // edge; it is dropped when it would run off the top of the screen.
        if let (Some(caption), Some(baseline)) = (
            self.menu_caption.as_ref(),
            caption_baseline(screen_height(), self.menu.len(), ascent, descent),
        ) {
            self.draw_line(caption, 40.0, baseline, MENU_TEXT_SIZE, WHITE);
        }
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
        // How many characters fit across the usable width; the helper guards a
        // degenerate slot width and caps the count, so a bad `style size`
        // cannot spin the walk (AUD-06).
        let usable = screen_width() - 80.0;
        let max_chars = char_capacity(usable, char_width);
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
    /// the current screen's rows — a list on Main and Rollback, a grid of
    /// cells on Save and Load — the hovered item and the keyboard selection
    /// lit in yellow.
    pub(super) fn draw_overlay(&self) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        let height = screen_height();
        let shade = Color::new(0.0, 0.0, 0.0, 0.6);
        draw_rectangle(0.0, 0.0, screen_width(), height, shade);
        match overlay.screen() {
            Screen::Main | Screen::Rollback | Screen::ConfirmQuit => {
                self.draw_overlay_list(overlay);
            }
            Screen::Save | Screen::Load | Screen::Gallery => self.draw_overlay_grid(overlay),
        }
    }

    /// Main, Rollback, and `ConfirmQuit` screens: a vertical list of rows,
    /// with a page counter under the band when the list spans several pages.
    fn draw_overlay_list(&self, overlay: &Overlay) {
        let rows = overlay.rows();
        let height = screen_height();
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
        if let Some((page, total)) = overlay.page_info() {
            let counter = format!("{page}/{total}");
            self.draw_centered(
                &counter,
                0.0,
                screen_width(),
                row_top + 26.0,
                PAGE_COUNTER_SIZE,
                GRAY,
            );
        }
    }

    /// Save / Load / Gallery screens: a centered grid of cells mirroring the state
    /// machine's [`Grid`] hit-testing, so what lights up is what activates,
    /// with the footer navigation bar below the tiles when the grid spans
    /// several pages.
    fn draw_overlay_grid(&self, overlay: &Overlay) {
        let rows = overlay.rows();
        let grid = Grid::new(rows.len(), screen_width(), screen_height());
        let (mouse_x, mouse_y) = mouse_position();
        let hovered = grid.index_at(mouse_x, mouse_y);
        for (index, row) in rows.iter().enumerate() {
            let Some((x, y, w, h)) = grid.cell_rect(index) else {
                continue;
            };
            let lit = hovered == Some(index) || overlay.selected() == Some(index);
            let border = if lit { YELLOW } else { GRAY };
            draw_rectangle(x, y, w, h, border);
            draw_rectangle(x + 3.0, y + 3.0, w - 6.0, h - 6.0, CELL_FILL);
            self.draw_cell(row, x, y, w, h);
        }
        self.draw_footer(overlay, mouse_x, mouse_y);
    }

    /// The footer navigation bar: page buttons in fixed slots around the
    /// centered page counter, lit on hover. Hidden when the screen fits
    /// one page.
    fn draw_footer(&self, overlay: &Overlay, mouse_x: f32, mouse_y: f32) {
        let layout = overlay.footer_layout(screen_width(), screen_height());
        if layout.buttons.is_empty() {
            return;
        }
        let hovered = footer::button_at(&layout, mouse_x, mouse_y);
        let (ascent, descent) = metrics(PAGE_COUNTER_SIZE);
        for (button, x, y, w, h) in &layout.buttons {
            let lit = hovered == Some(*button);
            let border = if lit { YELLOW } else { GRAY };
            draw_rectangle(*x, *y, *w, *h, border);
            draw_rectangle(*x + 2.0, *y + 2.0, *w - 4.0, *h - 4.0, CELL_FILL);
            let baseline = *y + (*h + ascent - descent) / 2.0;
            self.draw_centered(
                &button.to_string(),
                *x,
                *w,
                baseline,
                PAGE_COUNTER_SIZE,
                WHITE,
            );
        }
        if let Some((page, total)) = overlay.page_info() {
            let counter = format!("{page}/{total}");
            let (cx, cy) = layout.counter;
            self.draw_centered(
                &counter,
                cx - 60.0,
                120.0,
                cy + 6.0,
                PAGE_COUNTER_SIZE,
                GRAY,
            );
        }
    }

    /// One grid cell: the thumbnail fitted into its area, the slot name (or
    /// the CG title) and save date in the caption band; rows with neither a
    /// slot nor a thumbnail (the empty-load placeholder, locked gallery
    /// tiles) render as a single centered label.
    fn draw_cell(&self, row: &Row, x: f32, y: f32, w: f32, h: f32) {
        if row.slot.is_none() && row.thumbnail.is_none() {
            let (ascent, descent) = metrics(MENU_TEXT_SIZE);
            let baseline = y + (h + ascent - descent) / 2.0;
            self.draw_centered(&row.text, x, w, baseline, MENU_TEXT_SIZE, WHITE);
            return;
        }
        if let Some(path) = &row.thumbnail
            && let Some(texture) = self.textures.cached(path)
        {
            draw_thumbnail(&texture, x + 6.0, y + 6.0, w - 12.0, h - 12.0 - CELL_BAND);
        }
        self.draw_centered(&row.text, x, w, y + h - 26.0, CELL_TEXT_SIZE, WHITE);
        if let Some(subtitle) = &row.subtitle {
            self.draw_centered(subtitle, x, w, y + h - 8.0, CELL_DATE_SIZE, CELL_DATE_TINT);
        }
    }

    /// Draws `text` horizontally centered inside the cell box at `x` with
    /// width `w`, baseline `y`.
    fn draw_centered(&self, text: &str, x: f32, w: f32, y: f32, size: f32, color: Color) {
        let width = measure_text(text, Some(&self.font), font_size(size), 1.0).width;
        self.draw_line(text, x + (w - width) / 2.0, y, size, color);
    }
}
