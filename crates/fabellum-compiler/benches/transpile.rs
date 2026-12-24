// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Throughput benchmarks for the transpile pipeline (`.fbl` source → Rust).

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::Path;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};

use fabellum_compiler::{
    analyze,
    codegen::{self, Flavor},
    lexer, parser,
};

/// Path of the demo story, baked in at compile time.
const DEMO_STORY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/demo-vn/story.fbl"
);

/// Runs the full pipeline: tokens → AST → semantic analysis → Rust source.
fn transpile(source: &str) -> String {
    let tokens = lexer::tokenize(source).expect("story lexes");
    let program = parser::parse(&tokens).expect("story parses");
    analyze::analyze(&program).expect("story analyzes");
    codegen::generate_with(&program, Flavor::Graphics).expect("codegen succeeds")
}

/// Builds a synthetic story: `labels` labels chained by jumps, each holding
/// `lines` narration statements — a scaling probe for the whole pipeline.
/// The first label is `start`, the entry point the analyzer requires.
fn synthetic_story(labels: usize, lines: usize) -> String {
    let mut story = String::new();
    for label in 0..labels {
        let name = if label == 0 {
            "start".to_owned()
        } else {
            format!("bench_{label}")
        };
        let _ = writeln!(story, "label {name}:");
        for line in 0..lines {
            let _ = writeln!(story, "    narrator \"Bench line {label}.{line}.\"");
        }
        if label + 1 < labels {
            let _ = writeln!(story, "    jump bench_{}", label + 1);
        }
    }
    story
}

fn bench_transpile(criterion: &mut Criterion) {
    let demo = std::fs::read_to_string(Path::new(DEMO_STORY)).expect("demo story is readable");
    criterion.bench_function("demo_story", |b| {
        b.iter(|| transpile(black_box(&demo)));
    });

    let mut group = criterion.benchmark_group("scaling");
    for labels in [1usize, 4, 16] {
        let id = BenchmarkId::new("labels", u64::try_from(labels).expect("usize fits u64"));
        let story = synthetic_story(labels, 200);
        group.bench_function(id, |b| b.iter(|| transpile(black_box(&story))));
    }
    group.finish();
}

criterion_group!(benches, bench_transpile);
criterion_main!(benches);
