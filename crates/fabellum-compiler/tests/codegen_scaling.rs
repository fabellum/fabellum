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
