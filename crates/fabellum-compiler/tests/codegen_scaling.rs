// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use fabellum_compiler::{analyze, codegen, lexer, parser};
use std::fmt::Write as _;

fn generate(variables: usize, utterances: usize) -> String {
    let mut source = String::new();
    for index in 0..variables {
        writeln!(source, "let flag{index} = false").expect("write to string");
    }
    source.push_str("label start:\n");
    for _ in 0..utterances {
        source.push_str("    narrator \"Hello.\"\n");
    }
    source.push_str("    save \"auto\"\n    load \"auto\"\n");
    compile(&source)
}

fn compile(source: &str) -> String {
    let tokens = lexer::tokenize(source).expect("lex story");
    let program = parser::parse(&tokens).expect("parse story");
    analyze::analyze(&program).expect("analyze story");
    codegen::generate(&program).expect("generate Rust")
}

#[test]
fn adding_variables_has_the_same_cost_with_many_input_points() {
    let extra_variables_on_small_story = generate(32, 1).len() - generate(1, 1).len();
    let extra_variables_on_large_story = generate(32, 256).len() - generate(1, 256).len();
    assert_eq!(
        extra_variables_on_large_story, extra_variables_on_small_story,
        "adding story variables should grow the Rust source independently of the number of input points"
    );
}

#[test]
fn an_input_point_adds_a_small_amount_of_rust() {
    let extra_inputs = 255;
    let growth = generate(32, 1 + extra_inputs).len() - generate(32, 1).len();
    assert!(
        growth <= 512 * extra_inputs,
        "an extra input point added {} bytes on average",
        growth / extra_inputs
    );
}

#[test]
fn a_long_dialogue_has_bounded_async_states() {
    let source = generate(32, 4096);
    assert!(
        source.matches(".await").count() <= 8,
        "an uninterrupted dialogue should run as data through a bounded number of await points"
    );
}

/// The largest array a single hoisted `static` may hold.
const ARRAY_CAP: usize = 4096;

/// The entry count of every hoisted `static FBL_…` array in the source.
fn static_entry_counts(source: &str) -> Vec<usize> {
    source
        .split("static FBL_")
        .skip(1)
        .map(|block| {
            block
                .split_once("];")
                .map_or_else(|| usize::MAX, |(head, _)| head.matches("),").count())
        })
        .collect()
}

/// The body of one generated `async fn <name>` label.
fn async_fn_body<'a>(source: &'a str, name: &str) -> &'a str {
    let (_, rest) = source
        .split_once(&format!("async fn {name}"))
        .unwrap_or_else(|| panic!("missing label `{name}`"));
    rest.split_once("\nstatic ")
        .or_else(|| rest.split_once("\nfn "))
        .or_else(|| rest.split_once("\nasync fn "))
        .map_or(rest, |(body, _)| body)
}

#[test]
fn long_dialogue_data_lives_in_bounded_static_arrays() {
    let source = generate(32, 4096);
    let body = async_fn_body(&source, "start");
    assert!(
        !body.contains("(None,"),
        "dialogue lines must not be inline literals inside the label function"
    );
    assert_eq!(
        source.matches("static FBL_LINES_").count(),
        1,
        "a 4096-line run hoists into exactly one array"
    );
    for size in static_entry_counts(&source) {
        assert!(size <= ARRAY_CAP, "a hoisted array holds {size} entries");
    }
}

#[test]
fn very_long_dialogue_chunks_into_bounded_arrays() {
    let source = generate(1, 65_536);
    assert_eq!(
        source.matches("static FBL_LINES_").count(),
        65_536 / ARRAY_CAP,
        "a long run must chunk into bounded arrays"
    );
    for size in static_entry_counts(&source) {
        assert!(size <= ARRAY_CAP, "a hoisted array holds {size} entries");
    }
}

#[test]
fn narrator_pause_pairs_run_as_a_bounded_script() {
    let mut source = String::from("label start:\n");
    for _ in 0..256 {
        source.push_str("    narrator \"Question.\"\n    pause 0.1\n");
    }
    source.push_str("    save \"auto\"\n    load \"auto\"\n");
    let source = compile(&source);
    let body = async_fn_body(&source, "start");
    assert!(
        body.contains("fabellum_runtime::script::run"),
        "narrator and pause pairs must run as one interpretable script"
    );
    assert!(
        body.matches(".await").count() <= 8,
        "512 paced statements should suspend a bounded number of times"
    );
    for size in static_entry_counts(&source) {
        assert!(size <= ARRAY_CAP, "a hoisted array holds {size} entries");
    }
}

#[test]
fn the_dispatcher_has_bounded_async_states() {
    let mut story = String::from("label start:\n    jump scene0\n");
    for index in 0..1024 {
        writeln!(story, "label scene{index}:\n    return").expect("write to string");
    }
    let source = compile(&story);
    let (_, main) = source
        .split_once("fn main()")
        .expect("generated entry point");
    assert_eq!(
        main.matches(".await").count(),
        1,
        "one suspension point should dispatch any scene"
    );
}
