// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Runtime for Fabellum visual novels.
//!
//! Transpiled stories drive a [`game::Game`]: commands (`begin`, `jump`,
//! `narrator`, `say`, `scene`, `show`, `hide`, `menu`) mutate the flow and
//! render through a [`render::Renderer`]; queries (`take_label`,
//! `jump_pending`) read the dispatcher state (CQRS). Renderer commands are
//! async throughout: the terminal renderer suspends genuinely on stdin under
//! [`block_on`], while graphics renderers suspend between frames.

pub use serde;
pub mod achievements;
pub mod dialogue;
pub mod exec;
pub mod game;
pub mod journal;
pub mod machine;
pub mod render;
pub mod save;
pub mod script;

pub use crate::exec::block_on;

/// Items transpiled stories use without importing paths.
pub mod prelude {
    pub use crate::achievements::{is_unlocked, unlock};
    pub use crate::game::Game;
    pub use crate::render::{Renderer, Style, Transform};
    pub use crate::save::has as has_save;
    pub use crate::script::Step;
}
