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

fn check_tables(source: &str, entries: usize) {
    let sizes = source
        .split("static ITEMS:&[Action]=&[")
        .skip(1)
        .map(|block| {
            block
                .split_once("];")
                .unwrap()
                .0
                .matches("Action::")
                .count()
        })
        .collect::<Vec<_>>();
    assert_eq!(sizes.iter().sum::<usize>(), entries);
    assert!(sizes.iter().all(|n| *n <= 4096));
    assert!(!source.contains(".await"));
}

#[test]
fn long_dialogue_data_lives_in_bounded_static_arrays() {
    check_tables(&generate(32, 4096), 4096);
}

#[test]
fn very_long_dialogue_chunks_into_bounded_arrays() {
    check_tables(&generate(1, 16_385), 16_385);
}

#[test]
fn narrator_pause_pairs_have_bounded_tables() {
    let pairs = "    narrator \"Question.\"\n    pause 0.1\n".repeat(256);
    check_tables(&compile(&format!("label start:\n{pairs}")), 512);
}

#[test]
fn the_dispatcher_has_bounded_functions() {
    let mut story = String::from("label start:\n    jump scene0\n");
    for index in 0..1024 {
        writeln!(
            story,
            "label scene{index}:\n    jump scene{}",
            (index + 1) % 1024
        )
        .unwrap();
    }
    let source = compile(&story);
    assert!(!source.contains(".await"));
    assert_eq!(source.matches("fn page").count(), 9);
}

#[test]
fn mixed_scenes_never_emit_async_label_functions() {
    let source = compile(&format!(
        "label start:\n{}",
        "    narrator \"hello\"\n    show e happy\n    scene street\n".repeat(800)
    ));
    assert!(!source.contains("async fn start"));
    assert!(source.matches(".await").count() <= 1);
}
