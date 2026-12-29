// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! The scripted smoke takeover: `FBL_SMOKE_*` environment variables drive a
//! headless click-through of the overlay so e2e runs exercise the save,
//! load, and rollback paths without real input.

use macroquad::window::{next_frame, screen_height, screen_width};

use crate::overlay::{Input, Overlay};

use super::Gpu;

/// Frames each scripted smoke phase draws.
const SMOKE_PHASE_FRAMES: u64 = 10;

impl Gpu {
    /// The scripted smoke takeover (`FBL_SMOKE_LOAD` or `FBL_SMOKE_ROLLBACK`);
    /// returns `true` when the wait ended through it. Saves are requested on
    /// the first drawn frame by the wait loop instead (`FBL_SMOKE_SAVE`,
    /// `FBL_SMOKE_SAVE_AT`), so the capture sees a fully loaded scene.
    pub(super) async fn smoke_takeover(&mut self) -> bool {
        if let Some(slot) = self.smoke.take_load() {
            self.smoke_overlay_cycle().await;
            self.load_request = Some(slot);
            return true;
        }
        if let Some(target) = self.smoke.take_rollback() {
            self.smoke_rollback_cycle(target).await;
            return true;
        }
        false
    }

    /// Drives a scripted click-through of every overlay screen so smoke runs
    /// exercise the overlay drawing without real input: Main, Save, Load,
    /// Rollback, then closed.
    async fn smoke_overlay_cycle(&mut self) {
        self.overlay = Some(Overlay::shared_on(
            crate::overlay::Screen::Main,
            &self.slot_list().await,
            self.journal.clone(),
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
    pub(super) async fn smoke_rollback_cycle(&mut self, target: usize) {
        self.overlay = Some(Overlay::shared_on(
            crate::overlay::Screen::Main,
            &self.slot_list().await,
            self.journal.clone(),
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
            self.poll_textures();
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
}
