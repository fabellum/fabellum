// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! `fabellum-video`: the macroquad graphics backend for Fabellum stories.
//!
//! [`Gpu`] implements [`fabellum_runtime::render::Renderer`], so transpiled
//! stories drive it through the same [`fabellum_runtime::game::Game`] the
//! terminal uses. Generated graphics games enter through the re-exported
//! [`quad_main`] attribute with [`window_conf`]:
//!
//! ```no_run
//! use fabellum_video::window_conf;
//!
//! #[fabellum_video::quad_main(window_conf)]
//! async fn main() {
//!     let mut game = fabellum_runtime::game::Game::with_renderer(
//!         fabellum_video::Gpu::new(),
//!     );
//!     game.narrator("Hello").await;
//! }
//! ```
//!
//! # Smoke mode
//!
//! Setting `FBL_AUTOCLOSE` (to any value) turns on headless-ish smoke mode:
//! dialogue auto-advances every ~20 frames, menus always pick option 0, any
//! wait exceeding 600 frames exits with code 1, and every asset loaded from
//! `assets/` is announced on stderr (`fabellum: loaded <path>`) so tests can
//! assert real art was picked up. Scene transitions are announced too
//! (`fabellum: transition <name>`), and unknown transition names warn and
//! fall back to an instant switch.
//!
//! Setting `FBL_SMOKE_LOAD` to a slot name makes the first dialogue wait draw
//! a scripted click-through of the save/load overlay (main screen, save
//! screen, load screen, closed) and then request that slot, so the story
//! jumps to the checkpoint the slot holds.
//!
//! Setting `FBL_SMOKE_SAVE` to a slot name makes the first dialogue wait
//! request that slot once its first frame has been drawn and its textures
//! polled: the generated overlay check writes the checkpoint — with its
//! timestamp and screenshot thumbnail — so tests can assert a real save
//! lands on disk and the thumbnail shows the loaded scene.

mod assets;
mod audio;
mod backdrop;
mod capture;
mod font;
mod gpu;
mod grid;
mod layout;
mod menu;
mod overlay;
mod textbox;
mod transition;

pub use crate::gpu::Gpu;
pub use macroquad::main as quad_main;

/// Window configuration for generated games: 960×600, titled "Fabellum".
#[must_use]
pub fn window_conf() -> macroquad::conf::Conf {
    macroquad::conf::Conf {
        miniquad_conf: macroquad::miniquad::conf::Conf {
            window_width: 960,
            window_height: 600,
            window_title: "Fabellum".to_string(),
            ..Default::default()
        },
        ..Default::default()
    }
}
