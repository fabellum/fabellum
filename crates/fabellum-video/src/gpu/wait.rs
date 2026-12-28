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
use crate::overlay::{Action, Input, Nav, Overlay, Screen};

use super::Gpu;
use super::smoke_state::FRAME_CAP;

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

    /// Renders the open overlay until the player closes it or requests a
    /// load or rollback — the `overlay` statement's wait (spec §4.12). Smoke
    /// mode behaves like [`Self::wait_advance`]; under `FBL_AUTOCLOSE` the
    /// overlay closes itself and the wait ends.
    pub(super) async fn wait_overlay(&mut self) {
        if self.smoke_takeover().await {
            return;
        }
        // The `overlay` statement is how a story reaches its save files
        // (Ren'Py's load screen), so open directly on the load tiles.
        self.overlay = Some(Overlay::new_on(
            Screen::Load,
            &fabellum_runtime::save::slots(),
            &self.journal,
            screen_width(),
            screen_height(),
        ));
        loop {
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
            self.preload_overlay_thumbnails();
            self.frames += 1;
            self.exit_if_quitting();
            if self.smoke.autoclose() {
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
            // Closing or saving ends the wait through `overlay` becoming
            // `None`; a load or rollback ends it through the step's verdict.
            if self.step_overlay() || self.overlay.is_none() {
                self.frames = 0;
                return;
            }
        }
    }

    /// The shared frame loop: `timed` ends the wait once the duration
    /// elapses, in addition to input; Esc opens the overlay either way.
    async fn wait_frames(&mut self, timed: Option<f64>) {
        let mut clock = WaitClock::new(get_time());
        loop {
            self.draw();
            next_frame().await;
            self.textures.poll_pending();
            self.preload_overlay_thumbnails();
            self.frames += 1;
            self.exit_if_quitting();
            let expired = clock.expired(get_time(), timed, self.overlay.is_some());
            // Smoke injection (`FBL_SMOKE_SAVE`, `FBL_SMOKE_SAVE_AT`):
            // request a save once the first frame has been drawn and its
            // textures polled — the bug-#1 scenario where the player saves
            // without advancing the story, and the thumbnail must show the
            // loaded scene, not an empty framebuffer. These checks run before
            // the autoclose branch so smoke saves fire even under
            // `FBL_AUTOCLOSE=1`, which the e2e tests set.
            if self.frames == 1
                && let Some(slot) = self.smoke.take_save_at()
            {
                self.save_request = Some(slot);
            }
            // A pending save ends the wait: the generated overlay check
            // writes the checkpoint as soon as the statement returns, so the
            // slot exists on disk even if the player quits before advancing.
            if self.save_request.is_some() {
                self.frames = 0;
                return;
            }
            // Smoke injection (`FBL_SMOKE_QUIT`): main-menu mode only — the
            // hook proves the whole `main_menu on` → renderer → wait chain.
            if self.frames == 1 && self.main_menu && self.smoke.take_quit().is_some() {
                self.quit_request = true;
            }
            if self.smoke.autoclose() {
                if self.frames.is_multiple_of(20) {
                    self.capture_wait();
                    self.frames = 0;
                    return;
                }
                if self.frames > FRAME_CAP {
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
                self.open_esc_overlay();
                continue;
            }
            if is_mouse_button_pressed(MouseButton::Left)
                || is_key_pressed(KeyCode::Space)
                || is_key_pressed(KeyCode::Enter)
            {
                self.frames = 0;
                return;
            }
            if expired {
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
        if let Some(target) = self.smoke.take_rollback() {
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
            self.exit_if_quitting();
            if self.smoke.autoclose() {
                if self.frames.is_multiple_of(30) {
                    self.capture_wait();
                    self.frames = 0;
                    return 0;
                }
                if self.frames > FRAME_CAP {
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
                self.open_esc_overlay();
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

    /// Starts background loads for every open-overlay thumbnail so grid cells
    /// show their art as soon as it finishes loading.
    pub(super) fn preload_overlay_thumbnails(&mut self) {
        let Some(overlay) = &self.overlay else {
            return;
        };
        for row in overlay.rows() {
            if let Some(path) = &row.thumbnail {
                self.textures.preload(std::slice::from_ref(path));
            }
        }
    }

    /// Opens what Esc means in the current mode: the confirm-quit dialog in
    /// main-menu mode (bug #1B-4 — Esc there has no in-game meaning), the
    /// save/load overlay in game.
    fn open_esc_overlay(&mut self) {
        let slots = fabellum_runtime::save::slots();
        let overlay = if self.main_menu {
            Overlay::new_on(
                Screen::ConfirmQuit,
                &slots,
                &self.journal,
                screen_width(),
                screen_height(),
            )
        } else {
            Overlay::new(&slots, &self.journal, screen_width(), screen_height())
        };
        self.overlay = Some(overlay);
    }

    /// Ends the run once a quit was requested — the confirm-quit dialog's
    /// Yes row, or `FBL_SMOKE_QUIT` in main-menu mode. Every wait loop calls
    /// this before processing input.
    pub(super) fn exit_if_quitting(&self) {
        if self.quit_request {
            eprintln!("fabellum: quit");
            std::process::exit(0);
        }
    }

    /// Feeds one frame of player input to the open overlay; returns `true`
    /// when the wait must end (a load or a rollback was requested).
    pub(super) fn step_overlay(&mut self) -> bool {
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
            Some(overlay) => {
                if self.main_menu && input.esc {
                    // Main-menu mode: Esc backs straight out of the overlay;
                    // the in-game Main screen has nothing to offer here.
                    Action::Close
                } else {
                    overlay.step(&input)
                }
            }
            None => return false,
        };
        self.apply_overlay_action(action)
    }

    /// Applies one overlay action; returns `true` when the wait must end
    /// (a load or a rollback was requested). A quit sets `quit_request` and
    /// lets the loop's exit check end the run on the next frame.
    pub(super) fn apply_overlay_action(&mut self, action: Action) -> bool {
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
            Action::Quit => {
                self.overlay = None;
                self.quit_request = true;
                false
            }
            Action::View(path) => {
                // The tiles step aside; the gallery wait's loop top picks the
                // CG up and views it full-screen.
                self.overlay = None;
                self.view_request = Some(path);
                false
            }
        }
    }
}

struct WaitClock {
    previous: f64,
    elapsed: f64,
}

impl WaitClock {
    fn new(now: f64) -> Self {
        Self {
            previous: now,
            elapsed: 0.0,
        }
    }

    fn expired(&mut self, now: f64, timed: Option<f64>, overlay: bool) -> bool {
        let delta = now - self.previous;
        self.previous = now;
        if overlay {
            return false;
        }
        self.elapsed += delta.max(0.0);
        timed.is_some_and(|seconds| self.elapsed >= seconds)
    }
}

#[cfg(test)]
mod clock_tests {
    #[test]
    fn closing_an_overlay_preserves_the_unspent_pause() {
        let mut clock = super::WaitClock::new(100.0);
        let pause = Some(10.0);
        assert!(!clock.expired(104.0, pause, false));
        assert!(!clock.expired(150.0, pause, true));
        assert!(!clock.expired(155.0, pause, false));
        assert!(clock.expired(156.0, pause, false));
        assert!(!clock.expired(200.0, None, false));
    }
}
