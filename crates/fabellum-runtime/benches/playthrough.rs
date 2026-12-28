// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Playthrough benchmarks: the CPU cost of driving a story through `Game`
//! with a renderer that does no I/O. The story mirrors the shape of
//! transpiled games — a vars struct, per-label async fns, and a
//! `take_label` dispatcher under `block_on`.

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

async fn start<R: Renderer>(game: &mut Game<R>, _bench: &mut Bench) {
    let choice = game
        .menu(None, &["Continue", "Look around", "Give up"])
        .await;
    if choice == 2 {
        game.jump("fin");
        return;
    }
    game.jump("alpha");
}

async fn alpha<R: Renderer>(game: &mut Game<R>, bench: &mut Bench) {
    game.scene("street").at("night").with("fade").play().await;
    game.play_music("assets/audio/theme.wav", None).await;
    game.narrator("The city hums after midnight.").await;
    game.show("mei", Some("neutral"), None, None, None).await;
    game.say("mei", "There you are.").await;
    bench.visits += 1;
    game.jump("beta");
}

async fn beta<R: Renderer>(game: &mut Game<R>, bench: &mut Bench) {
    game.hide("mei", None).await;
    game.narrator("We should keep moving.").await;
    bench.visits += 1;
    game.jump("fin");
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
    game.begin("start");
    block_on(async {
        while let Some(label) = game.take_label() {
            match label.as_str() {
                "start" => start(&mut game, &mut bench).await,
                "alpha" => alpha(&mut game, &mut bench).await,
                "beta" => beta(&mut game, &mut bench).await,
                "fin" => fin(&mut game, &mut bench).await,
                _ => break,
            }
        }
    });
    bench.visits
}

/// Runs only as far as the first narration line — the headless analogue of
/// time-to-first-text (no window, no GPU: dispatch cost only).
fn first_text() {
    let mut game = Game::with_renderer(Noop);
    game.begin("first");
    block_on(async {
        while let Some(label) = game.take_label() {
            match label.as_str() {
                "first" => first_label(&mut game).await,
                _ => break,
            }
        }
    });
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
