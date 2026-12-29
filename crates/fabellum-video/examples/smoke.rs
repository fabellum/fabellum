// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! End-to-end smoke: drives one story beat through the GPU backend.
//!
//! Interactive: `cargo run -p fabellum-video --example smoke` — the window
//! waits for clicks and keys. Smoke mode: `FBL_AUTOCLOSE=1 cargo run -p
//! fabellum-video --example smoke` — every wait auto-advances and the process
//! exits 0 when the story ends (menus always pick option 0).

use fabellum_runtime::prelude::Game;
use fabellum_video::{Gpu, quad_main, window_conf};

#[quad_main(window_conf)]
async fn main() {
    let mut game = Game::with_renderer(Gpu::new());
    game.scene("street").play().await;
    game.narrator("The city hums after midnight.").await;
    game.say("Mei", "We shouldn't be here.").await;
    game.show("mei", None, Some("worried"), None, None, None)
        .await;
    let choice = game.menu(None, &["Leave.", "Stay."]).await;
    if choice == 0 {
        game.say("Mei", "Let's go. Now.").await;
        game.scene("office").play().await;
    } else {
        game.say("Mei", "You're right. I'm staying.").await;
        game.scene("rooftop").play().await;
    }
    game.hide("mei", None).await;
    game.narrator("The night is long.").await;
}
