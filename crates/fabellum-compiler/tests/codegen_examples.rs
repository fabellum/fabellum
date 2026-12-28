// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Public AST generation and source compilation must agree on both renderers.

use fabellum_compiler::{
    codegen::{Flavor, generate_with, machine},
    lexer::tokenize,
    parser::parse,
};

fn check(source: &str) {
    let program = parse(&tokenize(source).unwrap()).unwrap();
    for flavor in [Flavor::Terminal, Flavor::Graphics] {
        let rust = generate_with(&program, flavor).unwrap();
        let located = machine::compile_for(source, flavor).unwrap();
        for output in [rust, located] {
            assert!(output.contains("struct Story"));
            assert!(output.contains("fabellum_runtime::machine::play"));
            assert_eq!(
                output.contains("fabellum_video::"),
                flavor == Flavor::Graphics
            );
            assert_eq!(
                output.matches(".await").count(),
                usize::from(flavor == Flavor::Graphics)
            );
        }
    }
}

#[test]
fn hello() {
    check(include_str!("../../../examples/hello.fbl"));
}

#[test]
fn branching() {
    check(include_str!("../../../examples/branching.fbl"));
}

#[test]
fn demo() {
    check(include_str!("../../../examples/demo-vn/story.fbl"));
}
