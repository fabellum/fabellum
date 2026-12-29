// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! CPU cost of presentation commands with a no-op renderer.

use std::future::{Future, ready};

use criterion::{Criterion, criterion_group, criterion_main};

use fabellum_runtime::{
    block_on,
    prelude::{Game, Renderer, Transform},
};

/// A renderer that does nothing: benchmarks measure dispatch, not I/O.
struct Noop;

impl Renderer for Noop {
    async fn narrate(&mut self, _text: &str) {}

    async fn say(&mut self, _speaker: &str, _text: &str) {}

    async fn pause(&mut self) {}

    async fn scene(&mut self, _image: &str, _variant: Option<&str>, _transition: Option<&str>) {}

    async fn show(
        &mut self,
        _character: &str,
        _expression: Option<&str>,
        _transform: Option<&Transform>,
        _transition: Option<&str>,
        _zorder: Option<i32>,
    ) {
    }

    async fn hide(&mut self, _character: &str, _transition: Option<&str>) {}

    fn choose(&mut self, _caption: Option<&str>, _prompts: &[&str]) -> impl Future<Output = usize> {
        ready(0)
    }
}

/// Story state, mirroring a transpiled `Story` struct.
#[derive(Default)]
struct Bench {
    visits: i64,
}

async fn alpha<R: Renderer>(game: &mut Game<R>, bench: &mut Bench) {
    game.scene("street").at("night").with("fade").play().await;
    game.play_music(
        "assets/audio/theme.wav",
        fabellum_runtime::render::Fades::default(),
    )
    .await;
    game.narrator("The city hums after midnight.").await;
    game.show("mei", Some("neutral"), None, None, None).await;
    game.say("mei", "There you are.").await;
    bench.visits += 1;
}

async fn beta<R: Renderer>(game: &mut Game<R>, bench: &mut Bench) {
    game.hide("mei", None).await;
    game.narrator("We should keep moving.").await;
    bench.visits += 1;
}

async fn fin<R: Renderer>(game: &mut Game<R>, bench: &mut Bench) {
    game.narrator("The end.").await;
    bench.visits += 1;
}

/// Runs one full playthrough — start → alpha → beta → fin — and returns how
/// many labels completed.
fn playthrough() -> i64 {
    let mut game = Game::with_renderer(Noop);
    let mut bench = Bench::default();
    block_on(async {
        if game
            .menu(None, &["Continue", "Look around", "Give up"])
            .await
            != 2
        {
            alpha(&mut game, &mut bench).await;
            beta(&mut game, &mut bench).await;
        }
        fin(&mut game, &mut bench).await;
    });
    bench.visits
}

/// Runs only as far as the first narration line — the headless analogue of
/// time-to-first-text (no window, no GPU: dispatch cost only).
fn first_text() {
    let mut game = Game::with_renderer(Noop);
    block_on(first_label(&mut game));
}

async fn first_label<R: Renderer>(game: &mut Game<R>) {
    game.narrator("The city hums after midnight.").await;
}

fn bench_playthrough(criterion: &mut Criterion) {
    criterion.bench_function("first_text", |b| b.iter(first_text));
    criterion.bench_function("full_playthrough", |b| {
        b.iter(|| {
            let visits = playthrough();
            assert_eq!(visits, 3, "the dispatcher skipped a label");
        });
    });
}

criterion_group!(benches, bench_playthrough);
criterion_main!(benches);
