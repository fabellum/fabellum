// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Runtime for Fabellum visual novels.
//!
//! Generated stories emit actions. The machine driver performs them through
//! a renderer and restores snapshots directly on load or rollback.

pub use serde;
pub mod achievements;
mod atomic;
pub mod exec;
pub mod game;
pub mod journal;
pub mod machine;
pub mod render;
pub mod save;
pub mod storage;

pub use crate::exec::block_on;

/// Items transpiled stories use without importing paths.
pub mod prelude {
    pub use crate::achievements::{is_unlocked, unlock};
    pub use crate::game::Game;
    pub use crate::machine::Track;
    pub use crate::render::{Composite, Layer, LayerImage, Renderer, ShowCue, Style, Transform};
}
