// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Runtime for Fabellum visual novels.
//!
//! Transpiled stories drive a [`game::Game`]: commands (`begin`, `jump`,
//! `narrator`, `say`, `scene`, `show`, `hide`, `menu`) mutate the flow and
//! render through a [`render::Renderer`]; queries (`take_label`,
//! `jump_pending`) read the dispatcher state (CQRS). The v0.1 renderer draws
//! text in the terminal; graphics arrive in a later phase.

pub mod game;
pub mod render;

/// Items transpiled stories use without importing paths.
pub mod prelude {
    pub use crate::game::Game;
    pub use crate::render::Renderer;
}
