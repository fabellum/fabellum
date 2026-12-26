// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Frame waits for the GPU backend: advancing dialogue, picking menu rows,
//! and driving the save/load overlay, including the scripted smoke cycle.

use macroquad::input::{
    KeyCode, MouseButton, is_key_pressed, is_mouse_button_pressed, mouse_position,
};
use macroquad::time::get_time;
use macroquad::window::{next_frame, screen_height, screen_width};

use crate::menu::row_index_at;
use crate::overlay::{Action, Input, Nav, Overlay};

use super::Gpu;

/// Longest a smoke-mode wait draws before the run gives up with exit code 1.
const SMOKE_FRAME_CAP: u64 = 600;

/// Frames each scripted smoke phase draws.
const SMOKE_PHASE_FRAMES: u64 = 10;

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

impl Gpu {
    /// Renders frames until the player clicks, presses Space, or Enter;
    /// Esc opens the save/load overlay. In smoke mode (`FBL_SMOKE_LOAD=<slot>`),
    /// the first wait draws a scripted click-through of every overlay screen,
    /// then requests the load, so the story jumps to the slot's checkpoint.
    /// `FBL_SMOKE_SAVE=<slot>` requests a save of that slot instead, so the
    /// generated overlay check writes the checkpoint and its thumbnail.
    /// `FBL_SMOKE_ROLLBACK=<entry>` rewinds to that journal entry, so the
    /// generated overlay check resets the story and replays to the entry.
    pub(super) async fn wait_advance(&mut self) {
        if self.smoke_takeover().await {
            return;
        }
        self.wait_frames(None).await;
    }

    /// Renders frames until `seconds` elapse or the player clicks, presses
    /// Space, or Enter — whichever comes first (spec §4.4b); Esc opens the
    /// save/load overlay. Smoke mode behaves exactly like
    /// [`Self::wait_advance`]: the scripted takeover ignores real time.
    pub(super) async fn wait_timed(&mut self, seconds: f64) {
        if self.smoke_takeover().await {
            return;
        }
        self.wait_frames(Some(seconds)).await;
    }

    /// The scripted smoke takeover (`FBL_SMOKE_LOAD`, `FBL_SMOKE_SAVE`, or
    /// `FBL_SMOKE_ROLLBACK`); returns `true` when the wait ended through it.
    async fn smoke_takeover(&mut self) -> bool {
        if let Some(slot) = self.smoke_load.take() {
            self.smoke_overlay_cycle().await;
            self.load_request = Some(slot);
            return true;
        }
        if let Some(slot) = self.smoke_save.take() {
            self.save_request = Some(slot);
            return true;
        }
        if let Some(target) = self.smoke_rollback.take() {
            self.smoke_rollback_cycle(target).await;
            return true;
        }
        false
    }

    /// The shared frame loop: `timed` ends the wait once the duration
    /// elapses, in addition to input; Esc opens the overlay either way.
    async fn wait_frames(&mut self, timed: Option<f64>) {
        let start = get_time();
        loop {
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
            self.preload_overlay_thumbnails();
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
            if self.overlay.is_some() {
                if self.step_overlay() {
                    self.frames = 0;
                    return;
                }
                continue;
            }
            if is_key_pressed(KeyCode::Escape) {
                self.overlay = Some(Overlay::new(
                    &fabellum_runtime::save::slots(),
                    &self.journal,
                    screen_width(),
                    screen_height(),
                ));
                continue;
            }
            if is_mouse_button_pressed(MouseButton::Left)
                || is_key_pressed(KeyCode::Space)
                || is_key_pressed(KeyCode::Enter)
            {
                self.frames = 0;
                return;
            }
            if let Some(seconds) = timed
                && get_time() - start >= seconds
            {
                self.frames = 0;
                return;
            }
        }
    }

    /// Renders the menu until the player picks a row (smoke mode: option 0).
    /// Esc opens the save/load overlay; a load or rollback ends the wait with
    /// option 0, because the generated overlay check jumps before the branch
    /// runs. `FBL_SMOKE_ROLLBACK` drives the overlay on top of the choice
    /// scene — the bug #4 scenario, where the menu underneath must stay
    /// hidden while the overlay is open.
    pub(super) async fn wait_choice(&mut self) -> usize {
        if let Some(target) = self.smoke_rollback.take() {
            self.smoke_rollback_cycle(target).await;
            return 0;
        }
        loop {
            let (_, mouse_y) = mouse_position();
            self.hover = row_index_at(mouse_y, screen_height(), self.menu.len());
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
            self.preload_overlay_thumbnails();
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
            if self.overlay.is_some() {
                if self.step_overlay() {
                    self.frames = 0;
                    return 0;
                }
                continue;
            }
            if is_key_pressed(KeyCode::Escape) {
                self.overlay = Some(Overlay::new(
                    &fabellum_runtime::save::slots(),
                    &self.journal,
                    screen_width(),
                    screen_height(),
                ));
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
    pub(super) async fn pump(&mut self, frames: u64) {
        for _ in 0..frames {
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
        }
        self.frames = 0;
    }

    /// Drives a scripted click-through of every overlay screen so smoke runs
    /// exercise the overlay drawing without real input: Main, Save, Load,
    /// Rollback, then closed.
    async fn smoke_overlay_cycle(&mut self) {
        self.overlay = Some(Overlay::new(
            &fabellum_runtime::save::slots(),
            &self.journal,
            screen_width(),
            screen_height(),
        ));
        self.smoke_phase().await;
        self.smoke_click(0);
        self.smoke_phase().await;
        self.smoke_esc();
        self.smoke_phase().await;
        self.smoke_click(1);
        self.smoke_phase().await;
        self.smoke_esc();
        self.smoke_phase().await;
        self.smoke_click(2);
        self.smoke_phase().await;
        self.smoke_esc();
        self.smoke_phase().await;
        self.smoke_esc();
    }

    /// Drives a scripted rollback: open the overlay, click through to the
    /// Rollback screen, then pick the row carrying journal entry `target`.
    async fn smoke_rollback_cycle(&mut self, target: usize) {
        self.overlay = Some(Overlay::new(
            &fabellum_runtime::save::slots(),
            &self.journal,
            screen_width(),
            screen_height(),
        ));
        self.smoke_phase().await;
        self.smoke_click(2);
        self.smoke_phase().await;
        let index = self.overlay.as_ref().and_then(|overlay| {
            overlay
                .rows()
                .iter()
                .position(|row| row.entry == Some(target))
        });
        let Some(index) = index else {
            eprintln!("fabellum: smoke rollback: journal has no entry {target}");
            std::process::exit(1);
        };
        self.smoke_click(index);
    }

    /// Renders the open overlay for `SMOKE_PHASE_FRAMES` frames.
    async fn smoke_phase(&mut self) {
        for _ in 0..SMOKE_PHASE_FRAMES {
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
        }
        self.frames = 0;
    }

    /// Applies a click on row `index` of the open overlay.
    fn smoke_click(&mut self, index: usize) {
        let action = match self.overlay.as_mut() {
            Some(overlay) => overlay.click_row(index),
            None => return,
        };
        self.apply_overlay_action(action);
    }

    /// Applies an Esc press to the open overlay.
    fn smoke_esc(&mut self) {
        let action = match self.overlay.as_mut() {
            Some(overlay) => overlay.step(&Input {
                esc: true,
                ..Input::default()
            }),
            None => return,
        };
        self.apply_overlay_action(action);
    }

    /// Starts background loads for every open-overlay thumbnail so grid cells
    /// show their art as soon as it finishes loading.
    fn preload_overlay_thumbnails(&mut self) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        for row in overlay.rows() {
            if let Some(path) = &row.thumbnail {
                self.textures.preload(std::slice::from_ref(path));
            }
        }
    }

    /// Feeds one frame of player input to the open overlay; returns `true`
    /// when the wait must end (a load was requested).
    fn step_overlay(&mut self) -> bool {
        let (mouse_x, mouse_y) = mouse_position();
        let nav = if is_key_pressed(KeyCode::Up) {
            Nav::Up
        } else if is_key_pressed(KeyCode::Down) {
            Nav::Down
        } else if is_key_pressed(KeyCode::Left) {
            Nav::Left
        } else if is_key_pressed(KeyCode::Right) {
            Nav::Right
        } else if is_key_pressed(KeyCode::Enter) {
            Nav::Enter
        } else {
            Nav::None
        };
        let input = Input {
            mouse_x,
            mouse_y,
            screen_w: screen_width(),
            screen_h: screen_height(),
            esc: is_key_pressed(KeyCode::Escape),
            click: is_mouse_button_pressed(MouseButton::Left),
            nav,
        };
        let action = match self.overlay.as_mut() {
            Some(overlay) => overlay.step(&input),
            None => return false,
        };
        self.apply_overlay_action(action)
    }

    /// Applies one overlay action; returns `true` when the wait must end
    /// (a load or a rollback was requested).
    fn apply_overlay_action(&mut self, action: Action) -> bool {
        match action {
            Action::None => false,
            Action::Close => {
                self.overlay = None;
                false
            }
            Action::Save(slot) => {
                self.overlay = None;
                self.save_request = Some(slot);
                false
            }
            Action::Load(slot) => {
                self.overlay = None;
                self.load_request = Some(slot);
                true
            }
            Action::Rollback(index) => {
                self.overlay = None;
                self.rollback_request = Some(index);
                true
            }
        }
    }
}
