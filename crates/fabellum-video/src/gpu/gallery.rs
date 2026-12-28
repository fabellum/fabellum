// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The CG gallery wait: the `gallery` statement's screen (spec §4.12b) —
//! tiles of every `cg_` image, locked ones inert, unlocked ones viewed
//! full-screen.

use fabellum_runtime::render::GalleryItem;
use macroquad::input::{KeyCode, MouseButton, is_key_pressed, is_mouse_button_pressed};
use macroquad::window::{next_frame, screen_height, screen_width};

use crate::overlay::Overlay;

use super::{Gpu, smoke_state::FRAME_CAP};

impl Gpu {
    /// Renders the CG gallery until the player is done with it — the
    /// `gallery` statement's wait (spec §4.12b). Clicking an unlocked tile
    /// views the CG full-screen; Esc closes the gallery and the story resumes.
    /// Under `FBL_AUTOCLOSE` the tiles close themselves after a moment;
    /// `FBL_SMOKE_GALLERY=<cell>` additionally clicks that tile, so CI can
    /// exercise the viewing path without a mouse.
    pub(super) async fn wait_gallery(&mut self, items: &[GalleryItem]) {
        self.overlay = Some(Overlay::new_gallery(items, screen_width(), screen_height()));
        loop {
            // A tile click closed the tiles and queued a CG: view it
            // full-screen. A click-out reopens the gallery; Esc ends the wait.
            if let Some(path) = self.view_request.take()
                && self.view_cg(&path).await
            {
                self.overlay = Some(Overlay::new_gallery(items, screen_width(), screen_height()));
            }
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
            self.preload_overlay_thumbnails();
            self.frames += 1;
            self.exit_if_quitting();
            if self.smoke.autoclose() {
                // Smoke injection (`FBL_SMOKE_GALLERY=<cell>`): a scripted
                // click on that tile of the freshly opened gallery.
                if self.frames == 2
                    && let Some(cell) = self.smoke.take_gallery()
                    && let Some(action) =
                        self.overlay.as_mut().map(|overlay| overlay.click_row(cell))
                {
                    self.apply_overlay_action(action);
                }
                if self.view_request.is_some() {
                    continue;
                }
                if self.frames.is_multiple_of(20) {
                    self.overlay = None;
                    self.frames = 0;
                    return;
                }
                if self.frames > FRAME_CAP {
                    std::process::exit(1);
                }
                continue;
            }
            // Esc closes the gallery; a queued CG takes over the screen
            // instead of ending the wait.
            if self.step_overlay() || (self.overlay.is_none() && self.view_request.is_none()) {
                self.frames = 0;
                return;
            }
        }
    }

    /// Shows one CG full-screen until the player clicks (back to the gallery)
    /// or presses Esc (the gallery wait ends); returns whether the gallery
    /// reopens. The backdrop is stashed and restored around the viewing, and
    /// the dialogue frame is cleared so the picture stands alone.
    async fn view_cg(&mut self, path: &str) -> bool {
        if self.smoke.autoclose() {
            // Smoke marker (`FBL_AUTOCLOSE`): a CG was viewed full-screen.
            eprintln!("fabellum: viewed {path}");
        }
        let previous = self.scene_texture.clone();
        if let Some(texture) = self
            .textures
            .load(std::slice::from_ref(&path.to_string()))
            .await
        {
            self.scene_texture = Some(texture);
        }
        self.clear_sprites();
        self.menu.clear();
        self.hover = None;
        self.text.clear();
        self.speaker.clear();
        loop {
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
            self.frames += 1;
            self.exit_if_quitting();
            if self.smoke.autoclose() {
                if self.frames.is_multiple_of(20) {
                    // Scripted click-out: the gallery reopens.
                    self.scene_texture = previous;
                    self.frames = 0;
                    return true;
                }
                if self.frames > FRAME_CAP {
                    std::process::exit(1);
                }
                continue;
            }
            if is_key_pressed(KeyCode::Escape) {
                // Esc ends the viewing for good: the gallery wait is over.
                self.scene_texture = previous;
                self.frames = 0;
                return false;
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                // A click steps back into the gallery tiles.
                self.scene_texture = previous;
                self.frames = 0;
                return true;
            }
        }
    }
}
